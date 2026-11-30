//! DCN 4.1.0: the block's register bus guarded, the board's connectors
//! placed on the block, the display the firmware lit read back, its pipe
//! flipped, and its scan watched.
//!
//! Linux v7.3's `gmc_v12_0_get_vbios_fb_size()` returns 0 on Navi 48, so
//! amdgpu does not reserve the firmware's surface there. We read the display
//! chain back from the live registers, from the sink to the surface, as
//! `dc_validate_boot_timing` and its callees do, so bring-up without a reset
//! keeps a console the firmware lit. A state the walk does not understand is
//! not lit: with no monitor the firmware still leaves a pipe scanning, and a
//! reset leaves the block as power-on does.
//!
//! What a lit display's timing generator was seen to do on a navi 48, at
//! 1920x1080 and 60 Hz with a sampler reading it as fast as the bar answers:
//! it counts lines from the one the vertical sync pulse starts on, and steps
//! its frame count there, once the front porch that opens the blank has
//! passed; and it counts each line from where the horizontal pulse starts,
//! in steps of four pixels, which `OTG_H_TIMING_DIV_MODE_CURR` reads as 3
//! for (`H_TIMING_DIV_BY4`) though nothing asked for a division.

use core::num::{NonZeroU32, NonZeroU64};

use super::super::discovery_defs::DMU_HWID;
use super::super::dp::aux::{Channel, Fault, MAX_DATA, Reply, Request};
use super::super::error::{Error, ErrorKind};
use super::super::ih::v7_0::{IrqEvent, IrqIo};
use super::super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::super::list::List;
use super::super::platform::{Platform, field_get, field_set, rreg32, wreg32};
use super::super::props::ConnectorKind::DisplayPort;
use super::super::props::{
    Axis, Connector, ConnectorKind, Display, IpTable, MAX_CONNECTORS, Surface, Timing,
};
use super::super::reg::{Field, Reg, RegAt};
use super::super::vbios::{Path, Pin, Vbios};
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

const VSTARTUP_SRC: [u8; OTG.instances as usize] = [
    r::DCN_1_0__SRCID__DC_D1_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D2_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D3_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D4_OTG_VSTARTUP,
];
const FLIP_SRC: [u8; HUBP.instances as usize] = [
    r::DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP1_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP2_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP3_FLIP_INTERRUPT,
];

pub(crate) const CRC_WINDOWS: [[(Reg, Field, Field); 2]; 2] = [
    [
        (
            r::OTG0_OTG_CRC0_WINDOWA_X_CONTROL,
            r::OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_START,
            r::OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_END,
        ),
        (
            r::OTG0_OTG_CRC0_WINDOWA_Y_CONTROL,
            r::OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_START,
            r::OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_END,
        ),
    ],
    [
        (
            r::OTG0_OTG_CRC0_WINDOWB_X_CONTROL,
            r::OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_START,
            r::OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_END,
        ),
        (
            r::OTG0_OTG_CRC0_WINDOWB_Y_CONTROL,
            r::OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_START,
            r::OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_END,
        ),
    ],
];
const CRC_EITHER_WINDOW: u32 = 0;
/// Where a crc window finds the first pixel and the first row of the
/// surface a pipe shows. Measured on a navi 48, on the display its firmware
/// lit at the surface's own size, by turning single pixels of a surface and
/// flipping to it: the engine sums a raster of the mode's size in which the
/// surface lies one pixel right and one line down. The raster's line 0 is
/// not the surface's, and tells of the frame before: a window from 0, as
/// `dc_stream_configure_crc` sets one, sums the frame after a flip to what
/// neither surface sums to. Its column 0 is not the surface's either. From
/// 1 a window sums pixels of the surface alone: all but its last row and
/// its last column, which no window reaches. Whether a monitor is sent
/// that raster, or the surface where it belongs, the sums cannot say.
pub(crate) const CRC_WINDOW_ORIGIN: u32 = 1;

const DIG_BE_MODE_DP: u32 = 0;
const MPCC_BOT_NONE: u32 = 0xf;
const SURFACE_FORMAT_8888: u32 = 8;
const CROSSBAR_BLUE_FIRST: [u32; 2] = [2, 3];

/// How long the block's register bus waits on a register before it gives
/// up, and how long it then holds the request, in the bus's own units, as a
/// reset leaves both on a navi 48. The firmware leaves 0x4973 for the first
/// and turns the giving up off.
const BUS_TIMEOUT_DELAY: u32 = 0x1_0000;
const BUS_TIMEOUT_HOLD: u32 = 0x200;

/// Have the block's register bus give up on a register that does not
/// answer, for every client of it, as a reset leaves it doing. The
/// firmware turns that off, and then one read the card never answers (a
/// lookup table's data port while its memory is powered down) holds the
/// bus: every read after it waits out the pci completion timeout and comes
/// back all ones, and minutes later the host resets itself on an
/// uncorrected error. Guarded, that read comes back zero in under half a
/// millisecond on a navi 48, `RBBMIF_STATUS` names the client given up on,
/// and the bus answers on (the guest's `timeout` stage). A card with no
/// such block is left be.
pub(crate) fn guard_bus<P: Platform>(p: &P, ips: &IpTable) {
    let at = |reg| ips.reg_offset(DMU_HWID, reg).ok();
    let (Some(timeout), Some(off), Some(off_2)) = (
        at(r::RBBMIF_TIMEOUT),
        at(r::RBBMIF_TIMEOUT_DIS),
        at(r::RBBMIF_TIMEOUT_DIS_2),
    ) else {
        return;
    };
    let delay = field_set(0, r::RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_DELAY, BUS_TIMEOUT_DELAY);
    wreg32(
        p,
        timeout,
        field_set(
            delay,
            r::RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_TO_REQ_HOLD,
            BUS_TIMEOUT_HOLD,
        ),
    );
    // A bit for each client that is not to be timed out: none.
    wreg32(p, off, 0);
    wreg32(p, off_2, 0);
}

const HPD_PINS: [Field; HPD.instances as usize] = [
    r::DC_GPIO_HPD_A_DC_GPIO_HPD1_A,
    r::DC_GPIO_HPD_A_DC_GPIO_HPD2_A,
    r::DC_GPIO_HPD_A_DC_GPIO_HPD3_A,
    r::DC_GPIO_HPD_A_DC_GPIO_HPD4_A,
];
const DDC_PINS: [Reg; 4] = [
    r::DC_GPIO_DDC1_A,
    r::DC_GPIO_DDC2_A,
    r::DC_GPIO_DDC3_A,
    r::DC_GPIO_DDC4_A,
];

pub(crate) fn connectors(
    ips: &IpTable,
    vbios: &Vbios<'_>,
    out: &mut List<Connector, MAX_CONNECTORS>,
) -> Result<(), Error> {
    let at = |reg| Ok(ips.reg_offset(DMU_HWID, reg)?.dword());
    let hpd_at = at(r::DC_GPIO_HPD_A)?;
    let mut ddc_at = [0; DDC_PINS.len()];
    for (at_, reg) in ddc_at.iter_mut().zip(DDC_PINS) {
        *at_ = at(reg)?;
    }
    out.clear();
    vbios.paths(|path: Path| {
        let nowhere = |what| ErrorKind::VbiosInvalid.at(what, path.phy, 0u8);
        let hpd = path.hpd.and_then(|Pin { dword, bit }| {
            let pin = |field: &Field| u32::from(bit) == field.shift();
            HPD_PINS.iter().position(pin).filter(|_| dword == hpd_at)
        });
        let ddc = path
            .ddc
            .and_then(|pin| ddc_at.iter().position(|&at| at == pin.dword));
        let connector = Connector {
            max_mhz: path.max_mhz,
            kind: path.kind,
            phy: DIG
                .index(path.phy.into())
                .ok_or(nowhere("connector's phy on the display block"))?,
            hpd: hpd.ok_or(nowhere("connector's hot plug pin on the display block"))? as u8,
            aux: ddc.ok_or(nowhere("connector's ddc pins on the display block"))? as u8,
        };
        if out.push(connector) {
            Ok(())
        } else {
            Err(nowhere("connectors kept from the vbios"))
        }
    })
}

pub(crate) fn plugged<P: Platform>(
    p: &P,
    ips: &IpTable,
    connector: &Connector,
) -> Result<bool, Error> {
    let hpd = detector(connector)?;
    let status = rreg32(
        p,
        ips.reg_offset(DMU_HWID, HPD.nth(r::HPD0_DC_HPD_INT_STATUS, hpd))?,
    );
    let delayed = r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE_DELAYED;
    Ok(status != u32::MAX && field_get(status, delayed) != 0)
}

fn detector(connector: &Connector) -> Result<u8, Error> {
    HPD.index(connector.hpd.into())
        .ok_or(ErrorKind::InvalidArgument.at(
            "connector's hot plug detector",
            connector.phy,
            connector.hpd,
        ))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plug {
    Line { connector: u8, up: bool },
    Pulse { connector: u8 },
}

/// `watch` and `take` rewrite a detector's control from what they read
/// there: a host lets neither run while the other does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plugs {
    detectors: [Option<Detector>; HPD.instances as usize],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Detector {
    connector: u8,
    status: RegAt,
    control: RegAt,
    filter: RegAt,
    delays: u32,
}

const LINE_CONTEXTS: [u8; HPD.instances as usize] = [
    r::DCN_1_0__CTXID__DC_HPD1_INT,
    r::DCN_1_0__CTXID__DC_HPD2_INT,
    r::DCN_1_0__CTXID__DC_HPD3_INT,
    r::DCN_1_0__CTXID__DC_HPD4_INT,
];
const PULSE_CONTEXTS: [u8; HPD.instances as usize] = [
    r::DCN_1_0__CTXID__DC_HPD1_RX_INT,
    r::DCN_1_0__CTXID__DC_HPD2_RX_INT,
    r::DCN_1_0__CTXID__DC_HPD3_RX_INT,
    r::DCN_1_0__CTXID__DC_HPD4_RX_INT,
];

/// How long a detector waits before it believes its line has come up, and
/// has gone down, in steps of 10 ms.
const fn delays(kind: ConnectorKind) -> u32 {
    let (connect, disconnect) = match kind {
        ConnectorKind::DisplayPort => (8, 0),
        ConnectorKind::HdmiA => (50, 10),
    };
    r::HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_CONNECT_INT_DELAY.set(0, connect)
        | r::HPD0_DC_HPD_TOGGLE_FILT_CNTL_DC_HPD_DISCONNECT_INT_DELAY.set(0, disconnect)
}

const SETTLE_TRIES: u32 = 4;

pub(crate) fn plugs(ips: &IpTable, connectors: &[Connector]) -> Result<Plugs, Error> {
    let mut detectors = [None; HPD.instances as usize];
    for (index, connector) in (0..).zip(connectors) {
        let hpd = detector(connector)?;
        let at = |reg| ips.reg_offset(DMU_HWID, HPD.nth(reg, hpd));
        let slot = &mut detectors[usize::from(hpd)];
        if slot.is_some() {
            return Err(ErrorKind::VbiosInvalid.at(
                "hot plug detector of one connector",
                connector.phy,
                connector.hpd,
            ));
        }
        *slot = Some(Detector {
            connector: index,
            status: at(r::HPD0_DC_HPD_INT_STATUS)?,
            control: at(r::HPD0_DC_HPD_INT_CONTROL)?,
            filter: at(r::HPD0_DC_HPD_TOGGLE_FILT_CNTL)?,
            delays: delays(connector.kind),
        });
    }
    Ok(Plugs { detectors })
}

impl Plugs {
    pub fn watch<I: IrqIo>(&self, io: &I, on: bool) {
        let rx_ack = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_ACK.set(0, 1);
        let acks = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_ACK.set(rx_ack, 1);
        for d in self.detectors.iter().flatten() {
            if on {
                io.mmio_write32(d.filter, d.delays);
                let enables = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_EN.set(rx_ack, 1);
                d.settle(
                    io,
                    r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_EN.set(enables, 1),
                );
            } else {
                io.mmio_write32(d.control, acks);
            }
        }
    }

    pub fn take<I: IrqIo>(&self, io: &I, event: &IrqEvent) -> Option<Plug> {
        if event.client_id != SOC15_IH_CLIENTID_DCE
            || event.src_id != r::DCN_1_0__SRCID__DC_HPD1_INT
        {
            return None;
        }
        let context = u8::try_from(event.src_data[0]).ok()?;
        let of = |contexts: &[u8]| {
            let hpd = contexts.iter().position(|&c| c == context)?;
            *self.detectors.get(hpd)?
        };
        let enables = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_EN.mask()
            | r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_EN.mask();
        if let Some(d) = of(&LINE_CONTEXTS) {
            let up = d.settle(io, io.mmio_read32(d.control) & enables)?;
            Some(Plug::Line {
                connector: d.connector,
                up,
            })
        } else {
            let d = of(&PULSE_CONTEXTS)?;
            let control = io.mmio_read32(d.control);
            let ack = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_RX_INT_ACK;
            io.mmio_write32(d.control, field_set(control, ack, 1));
            Some(Plug::Pulse {
                connector: d.connector,
            })
        }
    }
}

impl Detector {
    /// Acknowledge the line's interrupt and arm it for the level the line is
    /// not at. The interrupt comes only as the line reaches the level armed
    /// for, so a line that moved between the reading and the arming is read
    /// and armed again.
    fn settle<I: IrqIo>(&self, io: &I, with: u32) -> Option<bool> {
        let sensed = || {
            let word = io.mmio_read32(self.status);
            let delayed = r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE_DELAYED;
            (word != u32::MAX).then_some(field_get(word, delayed) != 0)
        };
        let mut up = sensed()?;
        for _ in 0..SETTLE_TRIES {
            let control = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_ACK.set(with, 1);
            let polarity = r::HPD0_DC_HPD_INT_CONTROL_DC_HPD_INT_POLARITY;
            io.mmio_write32(self.control, polarity.set(control, (!up).into()));
            let now = sensed()?;
            if now == up {
                break;
            }
            up = now;
        }
        Some(up)
    }
}

const AUX: Row = Row {
    instances: r::DP_AUX_INSTANCES,
    dwords: r::DP_AUX_INSTANCE_DWORDS,
};
const _: () = assert!(AUX.instances as usize == DDC_PINS.len());

const DDC_PADS: [(Reg, Field); AUX.instances as usize] = [
    (r::DC_GPIO_DDC1_MASK, r::DC_GPIO_AUX_CTRL_5_DDC_PAD1_I2CMODE),
    (r::DC_GPIO_DDC2_MASK, r::DC_GPIO_AUX_CTRL_5_DDC_PAD2_I2CMODE),
    (r::DC_GPIO_DDC3_MASK, r::DC_GPIO_AUX_CTRL_5_DDC_PAD3_I2CMODE),
    (r::DC_GPIO_DDC4_MASK, r::DC_GPIO_AUX_CTRL_5_DDC_PAD4_I2CMODE),
];

/// What linux sets an aux engine's transmitter and receiver to
/// (`enc401_hw_init`, `dcn10_aux_initialize`).
const AUX_TX: u32 = 0x0002_1c7a;
const AUX_RX: u32 = 0x103d_1010;
const AUX_SOFTWARE: u32 = 1;
const AUX_OTHER: u32 = 2;
const AUX_POLL_US: u32 = 10;
const AUX_POLLS: u32 = 240;
const AUX_RESET_POLLS: u32 = 11;

pub(crate) struct Aux<'a, P> {
    p: &'a P,
    control: RegAt,
    request: RegAt,
    arb: RegAt,
    interrupt: RegAt,
    status: RegAt,
    data: RegAt,
}

impl<'a, P: Platform> Aux<'a, P> {
    pub(crate) fn open(p: &'a P, ips: &IpTable, connector: &Connector) -> Result<Self, Error> {
        let line = AUX
            .index(connector.aux.into())
            .filter(|_| connector.kind == DisplayPort);
        let line = line.ok_or(ErrorKind::Unsupported.at(
            "aux on the connector's line",
            connector.phy,
            connector.aux,
        ))?;
        let at = |reg| ips.reg_offset(DMU_HWID, reg);
        let engine = |reg| at(AUX.nth(reg, line));
        let aux = Self {
            p,
            control: engine(r::DP_AUX0_AUX_CONTROL)?,
            request: engine(r::DP_AUX0_AUX_SW_CONTROL)?,
            arb: engine(r::DP_AUX0_AUX_ARB_CONTROL)?,
            interrupt: engine(r::DP_AUX0_AUX_INTERRUPT_CONTROL)?,
            status: engine(r::DP_AUX0_AUX_SW_STATUS)?,
            data: engine(r::DP_AUX0_AUX_SW_DATA)?,
        };

        let (pad, i2c_mode) = DDC_PADS[usize::from(line)];
        let (pad, mode) = (at(pad)?, at(r::DC_GPIO_AUX_CTRL_5)?);
        let word = field_set(rreg32(p, pad), r::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1CLK_MASK, 0);
        let word = field_set(word, r::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1DATA_MASK, 0);
        wreg32(
            p,
            pad,
            field_set(word, r::DC_GPIO_DDC1_MASK_AUX_PAD1_MODE, 1),
        );
        wreg32(p, mode, field_set(rreg32(p, mode), i2c_mode, 0));
        wreg32(p, engine(r::DP_AUX0_AUX_DPHY_TX_CONTROL)?, AUX_TX);
        wreg32(p, engine(r::DP_AUX0_AUX_DPHY_RX_CONTROL0)?, AUX_RX);

        let was = rreg32(p, aux.control);
        let word = field_set(
            was,
            r::DP_AUX0_AUX_CONTROL_AUX_HPD_SEL,
            connector.hpd.into(),
        );
        let word = field_set(word, r::DP_AUX0_AUX_CONTROL_AUX_LS_READ_EN, 0);
        let on = field_set(word, r::DP_AUX0_AUX_CONTROL_AUX_EN, 1);
        if field_get(was, r::DP_AUX0_AUX_CONTROL_AUX_EN) != 0 {
            wreg32(p, aux.control, on);
            return Ok(aux);
        }
        let reset = r::DP_AUX0_AUX_CONTROL_AUX_RESET;
        let done = r::DP_AUX0_AUX_CONTROL_AUX_RESET_DONE;
        for level in [1, 0] {
            wreg32(p, aux.control, field_set(on, reset, level));
            if !aux.wait(aux.control, done, level, 1, AUX_RESET_POLLS) {
                return Err(ErrorKind::AuxFailed.at(
                    "aux engine through its reset",
                    aux.control,
                    level,
                ));
            }
        }
        Ok(aux)
    }

    fn wait(&self, reg: RegAt, field: Field, want: u32, us: u32, polls: u32) -> bool {
        for _ in 0..polls {
            if field_get(rreg32(self.p, reg), field) == want {
                return true;
            }
            self.p.delay_us(us);
        }
        field_get(rreg32(self.p, reg), field) == want
    }

    fn exchange(
        &self,
        request: &Request<'_>,
        reply: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        let p = self.p;
        let done = r::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE;
        let ack = field_set(
            rreg32(p, self.interrupt),
            r::DP_AUX0_AUX_INTERRUPT_CONTROL_AUX_SW_DONE_ACK,
            1,
        );
        wreg32(p, self.interrupt, ack);
        if !self.wait(self.status, done, 0, AUX_POLL_US, AUX_POLLS) {
            return Err(Fault::Busy);
        }

        let (header, len) = request.header();
        let bytes = header[..len].iter().chain(request.write);
        let word = field_set(
            rreg32(p, self.request),
            r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_START_DELAY,
            0,
        );
        let count = (len + request.write.len()) as u32;
        let word = field_set(word, r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_WR_BYTES, count);
        wreg32(p, self.request, word);
        let byte = r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA;
        let pinned = r::DP_AUX0_AUX_SW_DATA_AUX_SW_AUTOINCREMENT_DISABLE;
        let mut word = field_set(rreg32(p, self.data), r::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX, 0);
        word = field_set(word, r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW, 0);
        for (i, &b) in bytes.enumerate() {
            word = field_set(field_set(word, pinned, (i == 0).into()), byte, b.into());
            wreg32(p, self.data, word);
        }
        let go = field_set(
            rreg32(p, self.request),
            r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_GO,
            1,
        );
        wreg32(p, self.request, go);

        if !self.wait(self.status, done, 1, AUX_POLL_US, AUX_POLLS) {
            return Err(Fault::NoReply);
        }
        let status = rreg32(p, self.status);
        let any = |fields: &[Field]| fields.iter().any(|&f| field_get(status, f) != 0);
        if any(&[r::DP_AUX0_AUX_SW_STATUS_AUX_SW_HPD_DISCON]) {
            return Err(Fault::Unplugged);
        }
        if any(&[
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT_STATE,
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT,
        ]) {
            return Err(Fault::NoReply);
        }
        let count = field_get(status, r::DP_AUX0_AUX_SW_STATUS_AUX_SW_REPLY_BYTE_COUNT);
        let noise = any(&[
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_INVALID_STOP,
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_NO_DET,
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_H,
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_RECV_INVALID_L,
        ]);
        if count == 0 || noise {
            return Err(Fault::Garbled);
        }

        // The register reads back the index the engine has got to. Written
        // as zero in each of the three writes, the reply is read from its
        // start; written back as read, a navi 48 gave the request's bytes.
        let mut word = field_set(rreg32(p, self.data), r::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX, 0);
        wreg32(p, self.data, word);
        word = field_set(word, pinned, 1);
        wreg32(p, self.data, word);
        word = field_set(word, r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW, 1);
        wreg32(p, self.data, word);
        let next = || field_get(rreg32(p, self.data), byte) as u8;
        let answer = Reply::from_bits(next() >> 4).ok_or(Fault::Garbled)?;
        let got = (count as usize - 1).min(MAX_DATA);
        reply[..got].fill_with(next);
        Ok((answer, got))
    }
}

impl<P: Platform> Channel for Aux<'_, P> {
    fn transact(
        &mut self,
        request: &Request<'_>,
        data: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        let p = self.p;
        let owner = || {
            field_get(
                rreg32(p, self.arb),
                r::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS,
            )
        };
        if owner() == AUX_OTHER {
            return Err(Fault::Busy);
        }
        let ask = r::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_USE_AUX_REG_REQ;
        wreg32(p, self.arb, field_set(rreg32(p, self.arb), ask, 1));
        let result = match owner() {
            AUX_SOFTWARE => self.exchange(request, data),
            _ => Err(Fault::Busy),
        };
        let word = field_set(rreg32(p, self.arb), ask, 0);
        let given = r::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_DONE_USING_AUX_REG;
        wreg32(p, self.arb, field_set(word, given, 1));
        result
    }

    fn pause_us(&mut self, us: u32) {
        self.p.delay_us(us);
    }
}

/// Pipe `pipe`'s copy of pipe 0's `reg`.
fn on_pipe(reg: Reg, pipe: u8) -> Reg {
    HUBP.nth(reg, pipe)
}

fn need(holds: bool) -> Option<()> {
    holds.then_some(())
}

/// The display the firmware lit, read from the sink back to the surface,
/// and its scan. More than one may be lit: this is the first link
/// encoder's, and any other scans on unseen.
///
/// `mc_fb_base` is the GPU framebuffer aperture base (`MMMC_VM_FB_LOCATION_BASE << 24`),
/// used to translate the surface's address into a VRAM byte offset.
pub(crate) fn lit_display<P: Platform>(
    p: &P,
    ips: &IpTable,
    mc_fb_base: u64,
    vram_size: u64,
) -> Option<(Display, Scan)> {
    let at = |reg| ips.reg_offset(DMU_HWID, reg).ok();
    let read = |reg| Some(rreg32(p, at(reg)?));
    (0..DIG.instances).find_map(|be| display_behind(&at, &read, be, mc_fb_base, vram_size))
}

fn display_behind(
    at: &impl Fn(Reg) -> Option<RegAt>,
    read: &impl Fn(Reg) -> Option<u32>,
    be: u8,
    mc_fb_base: u64,
    vram_size: u64,
) -> Option<(Display, Scan)> {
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
    let h_timing = read(OTG.nth(r::OTG0_OTG_H_TIMING_CNTL, otg))?;
    let step_pixels = step_pixels(field_get(
        h_timing,
        r::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR,
    ))?;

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

    let display = Display {
        surface: surface_on(read, pipe, mc_fb_base, vram_size)?,
        timing,
        pipe,
        lit: true,
        hsync_low,
        vsync_low,
    };
    let row = u64::from(timing.h.total);
    let frame = row * u64::from(timing.v.total);
    let first = u64::from(active_start(timing.v)?) * row + u64::from(active_start(timing.h)?);
    let scan = Scan {
        row: NonZeroU32::new(timing.h.total.into())?,
        frame: NonZeroU32::new(u32::try_from(frame).ok()?)?,
        from_first: u32::try_from(frame.checked_sub(first)?).ok()?,
        blank_line: u32::from(timing.v.total).checked_sub(timing.v.front_porch.into())?,
        active: [timing.h.active, timing.v.active],
        step_pixels,
        vstartup_src: *VSTARTUP_SRC.get(usize::from(otg))?,
        flip_src: *FLIP_SRC.get(usize::from(pipe))?,
        position: at(OTG.nth(r::OTG0_OTG_STATUS_POSITION, otg))?,
        frames: at(OTG.nth(r::OTG0_OTG_STATUS_FRAME_COUNT, otg))?,
        sync: at(OTG.nth(r::OTG0_OTG_GLOBAL_SYNC_STATUS, otg))?,
        flipped: at(on_pipe(r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT, pipe))?,
        flip_control: at(on_pipe(r::HUBPREQ0_DCSURF_FLIP_CONTROL, pipe))?,
        crc_control: at(OTG.nth(r::OTG0_OTG_CRC_CNTL, otg))?,
        crc_windows: [
            at(OTG.nth(CRC_WINDOWS[0][0].0, otg))?,
            at(OTG.nth(CRC_WINDOWS[0][1].0, otg))?,
            at(OTG.nth(CRC_WINDOWS[1][0].0, otg))?,
            at(OTG.nth(CRC_WINDOWS[1][1].0, otg))?,
        ],
        crc_red_green: at(OTG.nth(r::OTG0_OTG_CRC0_DATA_RG, otg))?,
        crc_blue: at(OTG.nth(r::OTG0_OTG_CRC0_DATA_B, otg))?,
    };
    Some((display, scan))
}

fn step_pixels(div_mode: u32) -> Option<u8> {
    match div_mode {
        0 => Some(1),
        1 => Some(2),
        3 => Some(4),
        _ => None,
    }
}

fn active_start(a: Axis) -> Option<u32> {
    u32::from(a.total)
        .checked_sub(a.active.into())?
        .checked_sub(a.front_porch.into())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u16,
    pub pixel: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Blank,
    Flip,
}

/// `watch_blanks` and `take` rewrite one register, each from what it reads
/// there: a host lets neither run while the other does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    row: NonZeroU32,
    frame: NonZeroU32,
    from_first: u32,
    blank_line: u32,
    active: [u16; 2],
    step_pixels: u8,
    vstartup_src: u8,
    flip_src: u8,
    position: RegAt,
    frames: RegAt,
    sync: RegAt,
    flipped: RegAt,
    flip_control: RegAt,
    crc_control: RegAt,
    crc_windows: [RegAt; 4],
    crc_red_green: RegAt,
    crc_blue: RegAt,
}

impl Scan {
    pub const BLANKS: u32 = r::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT.get(u32::MAX) + 1;

    pub fn position<I: IrqIo>(&self, io: &I) -> Position {
        let word = io.mmio_read32(self.position);
        let line = field_get(word, r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT);
        let steps = field_get(word, r::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT);
        let (row, frame) = (NonZeroU64::from(self.row), NonZeroU64::from(self.frame));
        let at = u64::from(line) * row.get() + u64::from(steps) * u64::from(self.step_pixels);
        let since = (at % frame + u64::from(self.from_first)) % frame;
        Position {
            line: (since / row) as u16,
            pixel: (since % row) as u16,
        }
    }

    /// How many vertical blanks have begun, modulo `BLANKS`. The generator
    /// counts a frame where the vertical sync pulse starts, so a blank
    /// still in its front porch has begun uncounted. A count that moved
    /// between its two reads moved at that line, with nothing left to add.
    pub fn blanks<I: IrqIo>(&self, io: &I) -> u32 {
        let frames = || {
            field_get(
                io.mmio_read32(self.frames),
                r::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT,
            )
        };
        let before = frames();
        let line = field_get(
            io.mmio_read32(self.position),
            r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT,
        );
        let counted = frames();
        let porch = line >= self.blank_line && before == counted;
        (counted + u32::from(porch)) % Self::BLANKS
    }

    pub fn watch_blanks<I: IrqIo>(&self, io: &I, on: bool) {
        let word = io.mmio_read32(self.sync);
        let word = field_set(
            word,
            r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_EN,
            on.into(),
        );
        io.mmio_write32(
            self.sync,
            field_set(word, r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR, 1),
        );
    }

    pub(crate) fn watch_flips<I: IrqIo>(&self, io: &I) {
        let word = io.mmio_read32(self.flipped);
        let word = field_set(
            word,
            r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_MASK,
            1,
        );
        io.mmio_write32(
            self.flipped,
            field_set(
                word,
                r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR,
                1,
            ),
        );
    }

    pub fn watch_crc<I: IrqIo>(&self, io: &I, on: bool) {
        let control = io.mmio_read32(self.crc_control);
        if !on {
            let off = field_set(control, r::OTG0_OTG_CRC_CNTL_OTG_CRC_EN, 0);
            io.mmio_write32(self.crc_control, off);
            return;
        }
        let extents = self.active.iter().cycle();
        let windows = CRC_WINDOWS.as_flattened().iter().zip(self.crc_windows);
        for ((&(_, start, end), reg), &extent) in windows.zip(extents) {
            let word = field_set(io.mmio_read32(reg), start, CRC_WINDOW_ORIGIN);
            io.mmio_write32(reg, field_set(word, end, extent.into()));
        }
        let control = field_set(control, r::OTG0_OTG_CRC_CNTL_OTG_CRC_CONT_EN, 1);
        let control = field_set(
            control,
            r::OTG0_OTG_CRC_CNTL_OTG_CRC0_SELECT,
            CRC_EITHER_WINDOW,
        );
        io.mmio_write32(
            self.crc_control,
            field_set(control, r::OTG0_OTG_CRC_CNTL_OTG_CRC_EN, 1),
        );
    }

    pub fn crc<I: IrqIo>(&self, io: &I) -> [u16; 3] {
        let red_green = io.mmio_read32(self.crc_red_green);
        let blue = io.mmio_read32(self.crc_blue);
        [
            field_get(red_green, r::OTG0_OTG_CRC0_DATA_RG_CRC0_R_CR),
            field_get(red_green, r::OTG0_OTG_CRC0_DATA_RG_CRC0_G_Y),
            field_get(blue, r::OTG0_OTG_CRC0_DATA_B_CRC0_B_CB),
        ]
        .map(|sum| sum as u16)
    }

    pub fn recover<I: IrqIo>(&self, io: &I) -> bool {
        for (reg, clear) in [
            (
                self.sync,
                r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR,
            ),
            (
                self.flipped,
                r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR,
            ),
        ] {
            io.mmio_write32(reg, field_set(io.mmio_read32(reg), clear, 1));
        }
        // Read after the clearing: a flip taken since is one this tells of,
        // and its interrupt then tells of it again, to a host that by then
        // waits on none.
        let control = io.mmio_read32(self.flip_control);
        field_get(
            control,
            r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING,
        ) == 0
    }

    /// What `event` says the display did, if it is one of its interrupts.
    /// It is acknowledged at the card, which raises no next one of its kind
    /// before that (`dal_irq_service_ack`).
    pub fn take<I: IrqIo>(&self, io: &I, event: &IrqEvent) -> Option<Seen> {
        if event.client_id != SOC15_IH_CLIENTID_DCE {
            return None;
        }
        let (seen, reg, clear) = if event.src_id == self.vstartup_src {
            (
                Seen::Blank,
                self.sync,
                r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR,
            )
        } else if event.src_id == self.flip_src {
            (
                Seen::Flip,
                self.flipped,
                r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR,
            )
        } else {
            return None;
        };
        io.mmio_write32(reg, field_set(io.mmio_read32(reg), clear, 1));
        Some(seen)
    }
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
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::vec;

    use super::super::super::discovery::parse_discovery_binary;
    use super::super::super::dp;
    use super::super::super::dp::edid::BLOCK;
    use super::super::super::mem::VramAt;
    use super::super::super::mock::sink::Sink;
    use super::super::super::mock::{
        DMU_LIT, DMU_PHANTOM, DMU_WIPED, MOCK_MC_BASE, MOCK_VRAM_BYTES, MockPlatform,
        NAVI48_DISCOVERY, NAVI48_VBIOS,
    };
    use super::super::super::props::ConnectorKind::{DisplayPort, HdmiA};
    use super::super::super::props::DeviceProps;
    use super::*;

    const VRAM: u64 = MOCK_VRAM_BYTES as u64;

    fn connectors_of(image: &[u8]) -> Result<std::vec::Vec<Connector>, Error> {
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let vbios = Vbios::new(image).expect("the image is whole");
        connectors(&props.ips, &vbios, &mut props.connectors)?;
        Ok(props.connectors.as_slice().to_vec())
    }

    fn plugged_into(read: &str, sink: Sink) -> (MockPlatform, IpTable, Connector) {
        let card = card_as(read);
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let connector = connectors_of(NAVI48_VBIOS).unwrap()[2];
        card.plug(connector.aux.into(), connector.hpd, Some(sink));
        (card, props.ips, connector)
    }

    #[test]
    fn a_sink_is_read_over_aux_from_a_reset_and_after_the_firmware() {
        for read in [DMU_WIPED, DMU_LIT] {
            let monitor = Sink::monitor(Sink::edid_of(3));
            let (card, ips, connector) = plugged_into(read, monitor.clone());
            let mut aux = Aux::open(&card, &ips, &connector).expect("the line is set up");
            let mut caps = [0; 12];
            dp::aux::read(&mut aux, 0, &mut caps).unwrap();
            assert_eq!(caps, [0x12, 0x0a, 0x84, 1, 1, 0, 1, 0x40, 2, 0, 2, 0]);
            let mut edid = [0; 4 * BLOCK];
            assert_eq!(dp::edid::read(&mut aux, &mut edid), Ok(3 * BLOCK));
            assert_eq!(edid[..3 * BLOCK], monitor.edid[..]);
            dp::aux::write(&mut aux, 0x600, &[2]).unwrap();
            let seen = card.sink(connector.aux.into()).unwrap();
            assert_eq!(seen.dpcd[&0x600], 2);
            assert_eq!(seen.seen[0], [0x90, 0, 0, 11]);
        }
    }

    #[test]
    fn an_engine_is_reset_only_as_it_is_turned_on() {
        for (read, resets) in [(DMU_WIPED, 1), (DMU_LIT, 0)] {
            let (card, ips, connector) = plugged_into(read, Sink::monitor(vec![]));
            Aux::open(&card, &ips, &connector).unwrap();
            assert_eq!(card.aux_resets(connector.aux.into()), resets, "{read:.20}");
        }
    }

    #[test]
    fn a_sink_behind_the_engine_sees_what_it_would_asked_directly() {
        let mut sink = Sink::monitor(Sink::edid_of(3));
        (sink.most, sink.nacks, sink.lost, sink.garbled) = (7, 2, 1, 2);
        fn read(aux: &mut impl Channel) -> ([u8; 12], [u8; 4 * BLOCK], Result<usize, Error>) {
            let (mut caps, mut edid) = ([0; 12], [0; 4 * BLOCK]);
            let len = dp::aux::read(aux, 0, &mut caps).and_then(|_| dp::edid::read(aux, &mut edid));
            (caps, edid, len)
        }
        let mut direct = sink.clone();
        let asked = read(&mut direct);
        let (card, ips, connector) = plugged_into(DMU_WIPED, sink);
        let through = read(&mut Aux::open(&card, &ips, &connector).unwrap());
        assert_eq!(through, asked);
        assert_eq!(asked.2, Ok(3 * BLOCK));
        let behind = card.sink(connector.aux.into()).unwrap();
        assert_eq!(behind.seen, direct.seen);
        assert_eq!(behind.waited_us, direct.waited_us);
        assert!(direct.waited_us > 0);
    }

    #[test]
    fn an_engine_that_never_finishes_has_no_reply() {
        let (card, ips, connector) = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let mut aux = Aux::open(&card, &ips, &connector).unwrap();
        let control = AUX.nth(r::DP_AUX0_AUX_CONTROL, connector.aux);
        card.display_reg(control, |word| {
            field_set(word, r::DP_AUX0_AUX_CONTROL_AUX_EN, 0)
        });
        let silent = dp::aux::read(&mut aux, 0, &mut [0; 1]).unwrap_err();
        assert_eq!(
            (silent.kind, silent.what),
            (ErrorKind::AuxFailed, "sink did not reply to an aux request")
        );
    }

    #[test]
    fn a_sink_whose_hot_plug_line_drops_is_not_asked_again() {
        let (card, ips, connector) = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let detector = HPD.nth(r::HPD0_DC_HPD_INT_STATUS, connector.hpd);
        card.display_reg(detector, |_| 0);
        let mut aux = Aux::open(&card, &ips, &connector).unwrap();
        let gone = dp::aux::read(&mut aux, 0, &mut [0; 1]).unwrap_err();
        assert_eq!(
            (gone.kind, gone.what),
            (ErrorKind::AuxFailed, "sink unplugged")
        );
        assert!(card.sink(connector.aux.into()).unwrap().seen.is_empty());
    }

    #[test]
    fn an_engine_whose_registers_another_holds_is_busy() {
        let (card, ips, connector) = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let arb = AUX.nth(r::DP_AUX0_AUX_ARB_CONTROL, connector.aux);
        let held = r::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS;
        card.display_reg(arb, |word| field_set(word, held, AUX_OTHER));
        let mut aux = Aux::open(&card, &ips, &connector).unwrap();
        let busy = dp::aux::read(&mut aux, 0, &mut [0; 1]).unwrap_err();
        assert_eq!(
            (busy.kind, busy.what),
            (ErrorKind::AuxFailed, "aux channel was not free")
        );
        assert!(card.sink(connector.aux.into()).unwrap().seen.is_empty());
    }

    #[test]
    fn a_line_that_is_not_a_displayports_carries_no_aux() {
        let (card, ips, _) = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let hdmi = connectors_of(NAVI48_VBIOS).unwrap()[3];
        let refused = Aux::open(&card, &ips, &hdmi).err().map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::Unsupported));
    }

    #[test]
    fn a_detector_is_watched_for_one_connector_alone() {
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let board = connectors_of(NAVI48_VBIOS).unwrap();
        assert!(plugs(&props.ips, &board).is_ok());
        let mut shared = board.clone();
        shared[1].hpd = shared[0].hpd;
        let refused = plugs(&props.ips, &shared).err().map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::VbiosInvalid));
        shared[1].hpd = HPD.instances;
        let refused = plugs(&props.ips, &shared).err().map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::InvalidArgument));
    }

    #[test]
    fn a_connector_is_plugged_where_its_detector_senses_the_line_up() {
        let plugged_on = |read: &str| {
            let card = card_as(read);
            let mut props = DeviceProps::new();
            parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
            (connectors_of(NAVI48_VBIOS).unwrap().iter())
                .map(|c| plugged(&card, &props.ips, c).unwrap())
                .collect::<std::vec::Vec<_>>()
        };
        assert_eq!(plugged_on(DMU_LIT), [false, false, true, false]);
        assert_eq!(plugged_on(DMU_WIPED), [false, false, true, false]);
        assert_eq!(plugged_on(DMU_PHANTOM), [false; 4]);
    }

    #[test]
    fn a_navi_48s_connectors_are_placed_on_its_display_block() {
        let connector = |kind, phy, hpd, aux, max_mhz| Connector {
            max_mhz,
            kind,
            phy,
            hpd,
            aux,
        };
        assert_eq!(
            connectors_of(NAVI48_VBIOS).expect("the block has a place for each"),
            [
                connector(DisplayPort, 0, 0, 2, 13500),
                connector(DisplayPort, 1, 1, 1, 13500),
                connector(DisplayPort, 2, 2, 0, 13500),
                connector(HdmiA, 3, 3, 3, 12000),
            ]
        );
    }

    #[test]
    fn the_display_a_navi_48s_firmware_lit_is_on_a_connector_its_vbios_names() {
        let dumped = |name: &str| {
            let word = DMU_LIT.lines().find_map(|line| {
                let mut words = line.split_whitespace().skip(2);
                (words.next()? == name).then(|| words.next())?
            });
            u32::from_str_radix(word.expect("the dump has the register"), 16).unwrap()
        };
        let lit: std::vec::Vec<(u8, u8)> = (0..DIG.instances)
            .filter(|be| {
                let en = dumped(&std::format!("regDIG{be}_DIG_BE_EN_CNTL"));
                field_get(en, r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE) != 0
            })
            .map(|be| {
                let cntl = dumped(&std::format!("regDIG{be}_DIG_BE_CNTL"));
                (
                    be,
                    field_get(cntl, r::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT) as u8,
                )
            })
            .collect();
        assert_eq!(lit, [(2, 2)]);
        let named: std::vec::Vec<(u8, u8)> = connectors_of(NAVI48_VBIOS)
            .unwrap()
            .iter()
            .filter(|c| c.kind == DisplayPort)
            .map(|c| (c.phy, c.hpd))
            .collect();
        assert!(named.contains(&lit[0]), "{named:?}");
    }

    #[test]
    fn a_connector_whose_pin_the_block_does_not_have_is_refused() {
        let word =
            |image: &[u8], at: usize| usize::from(u16::from_le_bytes([image[at], image[at + 1]]));
        let tables = word(NAVI48_VBIOS, word(NAVI48_VBIOS, 0x48) + 32);
        let first_pin = word(NAVI48_VBIOS, tables + 28) + 4;
        for (at, turned) in [(first_pin, 0xb6), (first_pin + 4, 1)] {
            let mut image = NAVI48_VBIOS.to_vec();
            image[at] = turned;
            let sum = image.iter().fold(0u8, |sum, &b| sum.wrapping_add(b));
            image[0x21] = image[0x21].wrapping_sub(sum);
            let refused = connectors_of(&image).err().map(|e| e.kind);
            assert_eq!(refused, Some(ErrorKind::VbiosInvalid), "byte {at:#x}");
        }
    }

    fn card_as(read: &str) -> MockPlatform {
        let card = MockPlatform::new(false, false);
        card.display_as(read);
        card
    }

    fn lit_on(card: &MockPlatform) -> Display {
        scan_on(card).map(|(lit, _)| lit).unwrap_or_default()
    }

    fn scan_on(card: &MockPlatform) -> Option<(Display, Scan)> {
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
                "a horizontal counter that steps by no known count",
                r::OTG0_OTG_H_TIMING_CNTL,
                r::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR,
                2,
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
    fn a_guarded_bus_gives_up_as_a_reset_one_does() {
        let (lit, wiped) = (card_as(DMU_LIT), card_as(DMU_WIPED));
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let read = |card: &MockPlatform, reg| {
            rreg32(
                card,
                props
                    .ips
                    .reg_offset(DMU_HWID, reg)
                    .expect("a display register"),
            )
        };
        let guards = [
            r::RBBMIF_TIMEOUT,
            r::RBBMIF_TIMEOUT_DIS,
            r::RBBMIF_TIMEOUT_DIS_2,
        ];
        for reg in guards {
            assert_ne!(
                read(&lit, reg),
                read(&wiped, reg),
                "as the firmware left it"
            );
        }
        guard_bus(&lit, &props.ips);
        for reg in guards {
            assert_eq!(read(&lit, reg), read(&wiped, reg));
        }
    }

    struct Told(RefCell<VecDeque<u32>>);

    impl IrqIo for Told {
        fn mmio_read32(&self, _at: RegAt) -> u32 {
            self.0.borrow_mut().pop_front().expect("a read it was told")
        }

        fn mmio_write32(&self, _at: RegAt, _val: u32) {}

        fn vram_read32(&self, _at: VramAt) -> u32 {
            0
        }

        fn doorbell_write64(&self, _dword_index: u32, _val: u64) {}
    }

    fn told(words: &[u32]) -> Told {
        Told(RefCell::new(words.iter().copied().collect()))
    }

    fn counts(line: u32, steps: u32) -> u32 {
        let word = field_set(0, r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT, line);
        field_set(word, r::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT, steps)
    }

    #[test]
    fn a_scan_is_placed_from_its_frames_first_active_pixel() {
        let (_, scan) = scan_on(&card_as(DMU_LIT)).expect("lit");
        let at = |line, steps| {
            let Position { line, pixel } = scan.position(&told(&[counts(line, steps)]));
            (line, pixel)
        };
        assert_eq!(at(41, 48), (0, 0));
        assert_eq!(at(41, 49), (0, 4));
        assert_eq!(at(41, 47), (1124, 2196), "the line before, its blank");
        assert_eq!(at(1120, 549), (1079, 2004), "the last active line");
        assert_eq!(at(1121, 48), (1080, 0), "the blank's first");
        assert_eq!(at(0, 0), (1083, 2008), "where the generator counts from");
        let (line, pixel) = at(0x7fff, 0x7fff);
        assert!(line < LIT.timing.v.total && pixel < LIT.timing.h.total);

        let card = card_as(DMU_LIT);
        let div = r::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR;
        card.display_reg(r::OTG0_OTG_H_TIMING_CNTL, |word| field_set(word, div, 0));
        let (_, scan) = scan_on(&card).expect("lit");
        let place = scan.position(&told(&[counts(41, 192 + 7)]));
        assert_eq!((place.line, place.pixel), (0, 7));
        card.display_reg(r::OTG0_OTG_H_TIMING_CNTL, |word| field_set(word, div, 1));
        let (_, scan) = scan_on(&card).expect("lit");
        let place = scan.position(&told(&[counts(41, 96 + 7)]));
        assert_eq!((place.line, place.pixel), (0, 14));
    }

    #[test]
    fn a_blank_in_its_front_porch_is_counted_begun() {
        let (_, scan) = scan_on(&card_as(DMU_LIT)).expect("lit");
        let blanks = |before, line, after| scan.blanks(&told(&[before, counts(line, 0), after]));
        assert_eq!(blanks(7, 1120, 7), 7, "the last active line");
        assert_eq!(blanks(7, 1121, 7), 8, "the porch's first line");
        assert_eq!(blanks(7, 1124, 7), 8, "its last");
        assert_eq!(blanks(7, 1124, 8), 8, "the count stepping meanwhile");
        assert_eq!(blanks(8, 0, 8), 8, "the sync pulse's first line");
        assert_eq!(blanks(Scan::BLANKS - 1, 1121, Scan::BLANKS - 1), 0);
        assert_eq!(Scan::BLANKS, 1 << 24);
    }

    #[test]
    fn a_selector_past_a_row_names_no_block() {
        assert_eq!(OTG.index(3), Some(3));
        assert_eq!(OTG.index(4), None);
        assert_eq!(HPD.index(7), None);
    }
}
