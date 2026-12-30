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

use super::super::bus::{Bus, words};
use super::super::dp::aux::{Channel, Fault, MAX_DATA, Reply, Request};
use super::super::dp::wire::Picture;
use super::super::edid::Mode;
use super::super::error::{Error, ErrorKind};
use super::super::ih::v7_0::{IrqEvent, IrqIo};
use super::super::ih::v7_0_regs::SOC15_IH_CLIENTID_DCE;
use super::super::ledger::Wait;
use super::super::list::List;
use super::super::platform::{Platform, rreg32, wreg32};
use super::super::props::ConnectorKind::DisplayPort;
use super::super::props::{
    Axis, Connector, ConnectorKind, Display, FORMATS, IpTable, MAX_CONNECTORS, Pixels, Surface,
    Timing,
};
use super::super::reg::{Reg, RegAt, RegField};
use super::super::step;
use super::super::vbios::{Path, Pin, Vbios};
use super::v4_1_0_regs as r;

const PIPES: usize = r::HUBP0_DCHUBP_CNTL.instances() as usize;
const GENERATORS: usize = r::OTG0_OTG_CONTROL.instances() as usize;
const PHYS: usize = r::DIG0_DIG_BE_CNTL.instances() as usize;
const DETECTORS: usize = r::HPD0_DC_HPD_INT_STATUS.instances() as usize;
const OUTPUTS: usize = r::MPC_OUT0_MUX.instances() as usize;

const DPPCLK_EN: [RegField; PIPES] = [
    r::DPPCLK_CTRL_DPPCLK0_EN,
    r::DPPCLK_CTRL_DPPCLK1_EN,
    r::DPPCLK_CTRL_DPPCLK2_EN,
    r::DPPCLK_CTRL_DPPCLK3_EN,
];

const DP_DTO_INT: [RegField; GENERATORS] = [
    r::OTG_PIXEL_RATE_DIV_DPDTO0_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO1_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO2_INT,
    r::OTG_PIXEL_RATE_DIV_DPDTO3_INT,
];

const SYMCLK: [Reg; PHYS] = [
    r::SYMCLKA_CLOCK_ENABLE,
    r::SYMCLKB_CLOCK_ENABLE,
    r::SYMCLKC_CLOCK_ENABLE,
    r::SYMCLKD_CLOCK_ENABLE,
];

const CURSOR_LOCK: [Reg; OUTPUTS] = [
    r::CUR_VUPDATE_LOCK_SET0,
    r::CUR_VUPDATE_LOCK_SET1,
    r::CUR_VUPDATE_LOCK_SET2,
    r::CUR_VUPDATE_LOCK_SET3,
];

const VSTARTUP_SRC: [u8; GENERATORS] = [
    r::DCN_1_0__SRCID__DC_D1_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D2_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D3_OTG_VSTARTUP,
    r::DCN_1_0__SRCID__DC_D4_OTG_VSTARTUP,
];
const FLIP_SRC: [u8; PIPES] = [
    r::DCN_1_0__SRCID__HUBP0_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP1_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP2_FLIP_INTERRUPT,
    r::DCN_1_0__SRCID__HUBP3_FLIP_INTERRUPT,
];

pub(crate) const CRC_WINDOWS: [[RegField; 2]; 4] = [
    [
        r::OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_START,
        r::OTG0_OTG_CRC0_WINDOWA_X_CONTROL_OTG_CRC0_WINDOWA_X_END,
    ],
    [
        r::OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_START,
        r::OTG0_OTG_CRC0_WINDOWA_Y_CONTROL_OTG_CRC0_WINDOWA_Y_END,
    ],
    [
        r::OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_START,
        r::OTG0_OTG_CRC0_WINDOWB_X_CONTROL_OTG_CRC0_WINDOWB_X_END,
    ],
    [
        r::OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_START,
        r::OTG0_OTG_CRC0_WINDOWB_Y_CONTROL_OTG_CRC0_WINDOWB_Y_END,
    ],
];
const CRC_EITHER_WINDOW: u32 = 0;

pub(super) const DIG_MODE_DP: u32 = 0;
const MPCC_BOT_NONE: u32 = 0xf;
/// A linear surface is fetched as a plane (`DIM_TYPE`), in 8 KiB chunks of
/// at least 1 KiB, its requests at their fixed level of service.
const DIM_2D: u32 = 1;
const CHUNK_8K: u32 = 3;
const MIN_CHUNK_1K: u32 = 3;
const QOS_FIXED: u32 = 8;
const QOS_FLIP: u32 = 14;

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
/// and the bus answers on. A card with no
/// such block is left be.
pub(crate) fn guard_bus<P: Platform>(bus: Bus<'_, P>) {
    // A bit for each client that is not to be timed out: none.
    _ = bus.set(&[
        (r::RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_DELAY, BUS_TIMEOUT_DELAY),
        (
            r::RBBMIF_TIMEOUT_RBBMIF_TIMEOUT_TO_REQ_HOLD,
            BUS_TIMEOUT_HOLD,
        ),
        (r::RBBMIF_TIMEOUT_DIS.whole(), 0),
        (r::RBBMIF_TIMEOUT_DIS_2.whole(), 0),
    ]);
}

const HPD_PINS: [RegField; DETECTORS] = [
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
    let at = |reg| Ok::<_, Error>(ips.reg_at(reg)?.dword());
    let hpd_at = at(r::DC_GPIO_HPD_A)?;
    let mut ddc_at = [0; DDC_PINS.len()];
    for (at_, reg) in ddc_at.iter_mut().zip(DDC_PINS) {
        *at_ = at(reg)?;
    }
    out.clear();
    vbios.paths(|path: Path| {
        let nowhere = |what| ErrorKind::VbiosInvalid.at(what, path.phy, 0u8);
        let hpd = path.hpd.and_then(|Pin { dword, bit }| {
            let pin = |field: &RegField| u32::from(bit) == field.shift();
            HPD_PINS.iter().position(pin).filter(|_| dword == hpd_at)
        });
        let ddc = path
            .ddc
            .and_then(|pin| ddc_at.iter().position(|&at| at == pin.dword));
        let connector = Connector {
            max_mhz: path.max_mhz,
            kind: path.kind,
            phy: r::DIG0_DIG_BE_CNTL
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

pub(crate) fn plugged<P: Platform>(bus: Bus<'_, P>, connector: &Connector) -> Result<bool, Error> {
    let status = (bus.nth(detector(connector)?)).read(r::HPD0_DC_HPD_INT_STATUS)?;
    let delayed = r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE_DELAYED;
    Ok(status != u32::MAX && delayed.get(status) != 0)
}

pub(super) fn detector(connector: &Connector) -> Result<u8, Error> {
    (r::HPD0_DC_HPD_INT_STATUS.index(connector.hpd.into())).ok_or(ErrorKind::InvalidArgument.at(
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
    detectors: [Option<Detector>; DETECTORS],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Detector {
    connector: u8,
    status: RegAt,
    control: RegAt,
    filter: RegAt,
    delays: u32,
}

const LINE_CONTEXTS: [u8; DETECTORS] = [
    r::DCN_1_0__CTXID__DC_HPD1_INT,
    r::DCN_1_0__CTXID__DC_HPD2_INT,
    r::DCN_1_0__CTXID__DC_HPD3_INT,
    r::DCN_1_0__CTXID__DC_HPD4_INT,
];
const PULSE_CONTEXTS: [u8; DETECTORS] = [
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

pub(crate) fn plugs<P: Platform>(
    bus: Bus<'_, P>,
    connectors: &[Connector],
) -> Result<Plugs, Error> {
    let mut detectors = [None; DETECTORS];
    for (index, connector) in (0..=u8::MAX).zip(connectors) {
        let hpd = detector(connector)?;
        let at = |reg| bus.nth(hpd).at(reg);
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
            io.mmio_write32(d.control, ack.set(control, 1));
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
            (word != u32::MAX).then_some(delayed.get(word) != 0)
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

const AUXES: usize = r::DP_AUX0_AUX_CONTROL.instances() as usize;
const _: () = assert!(AUXES == DDC_PINS.len());

const DDC_PADS: [(Reg, RegField); AUXES] = [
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
    pub(crate) async fn open(bus: Bus<'a, P>, connector: &Connector) -> Result<Self, Error> {
        let line = (r::DP_AUX0_AUX_CONTROL.index(connector.aux.into()))
            .filter(|_| connector.kind == DisplayPort);
        let line = line.ok_or(ErrorKind::Unsupported.at(
            "aux on the connector's line",
            connector.phy,
            connector.aux,
        ))?;
        let (pad, i2c_mode) = DDC_PADS[usize::from(line)];
        let mask = r::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1CLK_MASK.mask()
            | r::DC_GPIO_DDC1_MASK_DC_GPIO_DDC1DATA_MASK.mask();
        let word = r::DC_GPIO_DDC1_MASK_AUX_PAD1_MODE.set(bus.read(pad)? & !mask, 1);
        bus.write(pad, word)?;
        bus.update(&[(i2c_mode, 0)])?;

        let bus = bus.nth(line);
        let aux = Self {
            p: bus.p,
            control: bus.at(r::DP_AUX0_AUX_CONTROL)?,
            request: bus.at(r::DP_AUX0_AUX_SW_CONTROL)?,
            arb: bus.at(r::DP_AUX0_AUX_ARB_CONTROL)?,
            interrupt: bus.at(r::DP_AUX0_AUX_INTERRUPT_CONTROL)?,
            status: bus.at(r::DP_AUX0_AUX_SW_STATUS)?,
            data: bus.at(r::DP_AUX0_AUX_SW_DATA)?,
        };

        bus.write(r::DP_AUX0_AUX_DPHY_TX_CONTROL, AUX_TX)?;
        bus.write(r::DP_AUX0_AUX_DPHY_RX_CONTROL0, AUX_RX)?;

        let was = rreg32(aux.p, aux.control);
        let word = r::DP_AUX0_AUX_CONTROL_AUX_HPD_SEL.set(was, connector.hpd.into());
        let word = r::DP_AUX0_AUX_CONTROL_AUX_LS_READ_EN.set(word, 0);
        let on = r::DP_AUX0_AUX_CONTROL_AUX_EN.set(word, 1);
        if r::DP_AUX0_AUX_CONTROL_AUX_EN.get(was) != 0 {
            wreg32(aux.p, aux.control, on);
            return Ok(aux);
        }
        let reset = r::DP_AUX0_AUX_CONTROL_AUX_RESET;
        let done = r::DP_AUX0_AUX_CONTROL_AUX_RESET_DONE;
        for level in [1, 0] {
            wreg32(aux.p, aux.control, reset.set(on, level));
            if !aux.wait(aux.control, done, level, 1, AUX_RESET_POLLS).await {
                return Err(ErrorKind::AuxFailed.at(
                    "aux engine through its reset",
                    aux.control,
                    level,
                ));
            }
        }
        Ok(aux)
    }

    async fn wait(&self, reg: RegAt, field: RegField, want: u32, us: u32, polls: u32) -> bool {
        let read = || field.get(rreg32(self.p, reg));
        step::until(
            self.p,
            Wait::Aux,
            (us, us.saturating_mul(polls)),
            read,
            |got| got == want,
        )
        .await
        .is_ok()
    }

    async fn exchange(
        &self,
        request: &Request<'_>,
        reply: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        let p = self.p;
        let done = r::DP_AUX0_AUX_SW_STATUS_AUX_SW_DONE;
        let ack =
            r::DP_AUX0_AUX_INTERRUPT_CONTROL_AUX_SW_DONE_ACK.set(rreg32(p, self.interrupt), 1);
        wreg32(p, self.interrupt, ack);
        if !self
            .wait(self.status, done, 0, AUX_POLL_US, AUX_POLLS)
            .await
        {
            return Err(Fault::Busy);
        }

        let (header, len) = request.header();
        let bytes = header[..len].iter().chain(request.write);
        let word = r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_START_DELAY.set(rreg32(p, self.request), 0);
        let count = len.saturating_add(request.write.len()) as u32;
        let word = r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_WR_BYTES.set(word, count);
        wreg32(p, self.request, word);
        let byte = r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA;
        let pinned = r::DP_AUX0_AUX_SW_DATA_AUX_SW_AUTOINCREMENT_DISABLE;
        let mut word = r::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX.set(rreg32(p, self.data), 0);
        word = r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW.set(word, 0);
        let mut first = true;
        for &b in bytes {
            word = byte.set(pinned.set(word, first.into()), b.into());
            first = false;
            wreg32(p, self.data, word);
        }
        let go = r::DP_AUX0_AUX_SW_CONTROL_AUX_SW_GO.set(rreg32(p, self.request), 1);
        wreg32(p, self.request, go);

        if !self
            .wait(self.status, done, 1, AUX_POLL_US, AUX_POLLS)
            .await
        {
            return Err(Fault::NoReply);
        }
        let status = rreg32(p, self.status);
        let any = |fields: &[RegField]| fields.iter().any(|&f| f.get(status) != 0);
        if any(&[r::DP_AUX0_AUX_SW_STATUS_AUX_SW_HPD_DISCON]) {
            return Err(Fault::Unplugged);
        }
        if any(&[
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT_STATE,
            r::DP_AUX0_AUX_SW_STATUS_AUX_SW_RX_TIMEOUT,
        ]) {
            return Err(Fault::NoReply);
        }
        let count = r::DP_AUX0_AUX_SW_STATUS_AUX_SW_REPLY_BYTE_COUNT.get(status);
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
        let mut word = r::DP_AUX0_AUX_SW_DATA_AUX_SW_INDEX.set(rreg32(p, self.data), 0);
        wreg32(p, self.data, word);
        word = pinned.set(word, 1);
        wreg32(p, self.data, word);
        word = r::DP_AUX0_AUX_SW_DATA_AUX_SW_DATA_RW.set(word, 1);
        wreg32(p, self.data, word);
        let next = || byte.get(rreg32(p, self.data)) as u8;
        let answer = Reply::from_bits(next() >> 4).ok_or(Fault::Garbled)?;
        let got = (count as usize - 1).min(MAX_DATA);
        reply[..got].fill_with(next);
        Ok((answer, got))
    }
}

impl<P: Platform> Channel for Aux<'_, P> {
    async fn transact(
        &mut self,
        request: &Request<'_>,
        data: &mut [u8; MAX_DATA],
    ) -> Result<(Reply, usize), Fault> {
        let p = self.p;
        let owner = || r::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS.get(rreg32(p, self.arb));
        if owner() == AUX_OTHER {
            return Err(Fault::Busy);
        }
        let ask = r::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_USE_AUX_REG_REQ;
        wreg32(p, self.arb, ask.set(rreg32(p, self.arb), 1));
        let result = match owner() {
            AUX_SOFTWARE => self.exchange(request, data).await,
            _ => Err(Fault::Busy),
        };
        let word = ask.set(rreg32(p, self.arb), 0);
        let given = r::DP_AUX0_AUX_ARB_CONTROL_AUX_SW_DONE_USING_AUX_REG;
        wreg32(p, self.arb, given.set(word, 1));
        result
    }

    async fn pause_us(&mut self, us: u32) {
        step::pause_us(self.p, us).await;
    }
}

fn need(holds: bool) -> Option<()> {
    holds.then_some(())
}

/// A display's way through the block, from the pipe that fetches its
/// surface to the back end that drives its phy. It is derived from the
/// connector, never read back: phy disable clears `DIG_FE_SOURCE_SELECT`,
/// and `DIG_SOURCE_SELECT == 0` reads the same for OTG 0 and unassigned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Route {
    pub(crate) be: u8,
    fe: u8,
    otg: u8,
    opp: u8,
    pipe: u8,
}

#[derive(Clone, Copy)]
struct Way<'a, P> {
    be: Bus<'a, P>,
    fe: Bus<'a, P>,
    otg: Bus<'a, P>,
    opp: Bus<'a, P>,
    pipe: Bus<'a, P>,
}

impl Route {
    /// The route of the display behind the phy `be`: the front end of the
    /// same number, and the first pipe through, as the firmware lights a
    /// navi 48's one display.
    pub(crate) const fn of(be: u8) -> Self {
        Self {
            be,
            fe: be,
            otg: 0,
            opp: 0,
            pipe: 0,
        }
    }

    const fn on<P: Platform>(self, bus: Bus<'_, P>) -> Way<'_, P> {
        Way {
            be: bus.nth(self.be),
            fe: bus.nth(self.fe),
            otg: bus.nth(self.otg),
            opp: bus.nth(self.opp),
            pipe: bus.nth(self.pipe),
        }
    }
}

fn route_behind<P: Platform>(bus: Bus<'_, P>, be: u8) -> Option<Route> {
    let read = |nth, field| bus.nth(nth).get(field).ok();
    let source = read(be, r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT)?;
    need(source.is_power_of_two())?;
    let fe = r::DIG0_DIG_FE_CNTL.index(source.trailing_zeros())?;

    let source = read(fe, r::DIG0_DIG_FE_CNTL_DIG_SOURCE_SELECT)?;
    let otg = r::OTG0_OTG_CONTROL.index(source)?;
    let interlaced = read(otg, r::OTG0_OTG_INTERLACE_CONTROL_OTG_INTERLACE_ENABLE)?;
    need(interlaced == 0)?;
    let odm = bus.nth(otg).gets([
        r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT,
        r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_SEG0_SRC_SEL,
    ]);
    let [segments, source] = odm.ok()?;
    need(segments == 0)?;
    let opp = r::MPC_OUT0_MUX.index(source)?;

    let mpcc = r::MPCC0_MPCC_OPP_ID.index(read(opp, r::MPC_OUT0_MUX_MPC_OUT_MUX)?)?;
    need(read(mpcc, r::MPCC0_MPCC_OPP_ID_MPCC_OPP_ID)? == u32::from(opp))?;
    need(read(mpcc, r::MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL)? == MPCC_BOT_NONE)?;
    let pipe = r::HUBP0_DCHUBP_CNTL.index(read(mpcc, r::MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL)?)?;
    Some(Route {
        be,
        fe,
        otg,
        opp,
        pipe,
    })
}

pub(super) fn backend_on<P: Platform>(be: Bus<'_, P>) -> Result<bool, Error> {
    let [clocked, mode, enabled] = be.gets([
        r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN,
        r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE,
        r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE,
    ])?;
    Ok(clocked != 0 && mode == DIG_MODE_DP && enabled != 0)
}

fn display_live<P: Platform>(bus: Bus<'_, P>, route: Route) -> bool {
    route.on(bus).otg.on(r::OTG0_OTG_CONTROL_OTG_MASTER_EN) == Ok(true)
        && stream_on(bus, route) == Ok(true)
        && picture(bus, route) == Ok(Picture::Live)
}

pub(crate) fn lit_route<P: Platform>(bus: Bus<'_, P>) -> Option<Route> {
    (0..PHYS as u8).find_map(|phy| {
        let be = bus.nth(phy);
        need(backend_on(be) == Ok(true))?;
        let hpd = be.get(r::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT).ok()?;
        let hpd = bus.nth(r::HPD0_DC_HPD_INT_STATUS.index(hpd)?);
        need(hpd.on(r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE) == Ok(true))?;
        need(be.on(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE) == Ok(true))?;

        let route = route_behind(bus, phy)?;
        need(route == Route::of(phy) && display_live(bus, route))?;
        Some(route)
    })
}

fn no_timing(route: Route) -> Error {
    ErrorKind::Unsupported.at("the lit pipe's timing", route.otg, 0u8)
}

/// Set the lit pipe up for a memory clock that switches, which the
/// firmware's never does: a switch may begin only where the pipe rides it
/// out.
pub(crate) async fn adopt<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<(), Error> {
    let Way { otg, pipe, .. } = route.on(bus);
    cursor(bus, route, None)?;
    rest(bus, route).await?;
    pass_through(pipe)?;
    let lit = timing(otg).ok_or(no_timing(route))?.timing;
    let vstartup = otg.get(r::OTG0_OTG_VSTARTUP_PARAM_VSTARTUP_START)?;
    let refused = ErrorKind::Unsupported.at("the lit pipe's pixel rate", route.otg, 0u8);
    pipe.update(&[(
        r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL_MIN_TTU_VBLANK,
        ttu_in_blank(vstartup, &lit).ok_or(refused)?,
    )])?;
    otg.update(&[(
        r::OTG0_OTG_PSTATE_REGISTER_OTG_PSTATE_KEEPOUT_START,
        switch_lines(&lit).ok_or(refused)?,
    )])
}

/// Whether `route`'s pipe is powered down, as a reset leaves it.
pub(crate) fn gated<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<bool, Error> {
    (route.on(bus).pipe).on(r::DOMAIN0_PG_STATUS_DOMAIN_PGFSM_PWR_STATUS)
}

/// Power `pipe`'s hub and pixel processor up, which a reset leaves gated,
/// as `dcn32_hubp_pg_control` does, holding the gates' request line only
/// while it asks.
async fn power_up<P: Platform>(pipe: Bus<'_, P>) -> Result<(), Error> {
    let gates = pipe.nth(0);
    let was = gates.read(r::DC_IP_REQUEST_CNTL)?;
    gates.update(&[(r::DC_IP_REQUEST_CNTL_IP_REQUEST_EN, 1)])?;
    pipe.update(&[(r::DOMAIN0_PG_CONFIG_DOMAIN_POWER_GATE, 0)])?;
    let status = r::DOMAIN0_PG_STATUS_DOMAIN_PGFSM_PWR_STATUS;
    let on = wait(&pipe, status, 0, 1, 1000).await;
    gates.write(r::DC_IP_REQUEST_CNTL, was)?;
    on
}

/// The hub counts in its own reference cycles: the crystal's, over two
/// (`DCHUBBUB_GLOBAL_TIMER_REFDIV`), as amdgpu sets it on a navi 48.
const HUB_REFDIV: u32 = 2;
const HUB_HZ: u64 = CRYSTAL_HZ / HUB_REFDIV as u64;

/// In hub cycles: how long a request waits before it is urgent, how long a
/// memory clock switch lasts, and the rest of the arbiter's watermarks, both
/// sets alike, as amdgpu's mode library gives them for one plane on a navi
/// 48 (read off the card under amdgpu, the same at every mode).
const URGENT_CYCLES: u32 = 840;
const SWITCH_CYCLES: u32 = 20_840;
const WATERMARKS: [(Reg, u32); 14] = [
    (r::DCHUBBUB_ARB_DATA_URGENCY_WATERMARK_A, URGENT_CYCLES),
    (r::DCHUBBUB_ARB_DATA_URGENCY_WATERMARK_B, URGENT_CYCLES),
    (r::DCHUBBUB_ARB_USR_RETRAINING_WATERMARK_A, 840),
    (r::DCHUBBUB_ARB_USR_RETRAINING_WATERMARK_B, 840),
    (r::DCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_A, 840),
    (r::DCHUBBUB_ARB_REFCYC_PER_TRIP_TO_MEMORY_B, 840),
    (r::DCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_A, 2937),
    (r::DCHUBBUB_ARB_ALLOW_SR_ENTER_WATERMARK_B, 2937),
    (r::DCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_A, 2287),
    (r::DCHUBBUB_ARB_ALLOW_SR_EXIT_WATERMARK_B, 2287),
    (
        r::DCHUBBUB_ARB_UCLK_PSTATE_CHANGE_WATERMARK_A,
        SWITCH_CYCLES,
    ),
    (
        r::DCHUBBUB_ARB_UCLK_PSTATE_CHANGE_WATERMARK_B,
        SWITCH_CYCLES,
    ),
    (r::DCHUBBUB_ARB_FCLK_PSTATE_CHANGE_WATERMARK_A, 840),
    (r::DCHUBBUB_ARB_FCLK_PSTATE_CHANGE_WATERMARK_B, 840),
];

/// Have the hub count, and its arbiter wait as long as it must.
fn hub<P: Platform>(bus: Bus<'_, P>) -> Result<(), Error> {
    bus.update(&[
        (
            r::DCHUBBUB_GLOBAL_TIMER_CNTL_DCHUBBUB_GLOBAL_TIMER_REFDIV,
            HUB_REFDIV,
        ),
        (
            r::DCHUBBUB_GLOBAL_TIMER_CNTL_DCHUBBUB_GLOBAL_TIMER_ENABLE,
            1,
        ),
    ])?;
    WATERMARKS
        .iter()
        .try_for_each(|&(reg, word)| bus.write(reg, word))
}

/// How many lines a frame's fetch begins before its first, in quarter
/// lines, and as how many lines are fetched in each of them, in 2^-19: ten
/// and a half lines, at one line a line, as amdgpu's mode library gives a
/// linear 8-bit surface at 1080p.
const PREFETCH_QUARTERS: u32 = 42;
const ONE_LINE_A_LINE: u32 = 1 << 19;

/// Give `route`'s pipe all a reset takes from it that is the same at every
/// mode: power, clocks, and a path from the hub through the pixel processor,
/// blender and output pipe to the timing generator, for one linear surface
/// of four-byte pixels, unscaled, as amdgpu sets the same.
async fn rest<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<(), Error> {
    let Way { otg, opp, pipe, .. } = route.on(bus);
    power_up(pipe).await?;
    hub(bus)?;

    // The pipe's clock runs at the block's whole pipe clock.
    pipe.set(&[
        (r::DPPCLK0_DTO_PARAM_DPPCLK0_DTO_PHASE, 0xff),
        (r::DPPCLK0_DTO_PARAM_DPPCLK0_DTO_MODULO, 0xff),
    ])?;
    let dppclk = (DPPCLK_EN.get(usize::from(route.pipe))).ok_or(ErrorKind::Unsupported.at(
        "a pipe clock",
        route.pipe,
        route.otg,
    ))?;
    bus.update(&[(*dppclk, 1)])?;
    pipe.update(&[
        (r::HUBP0_HUBP_CLK_CNTL_HUBP_CLOCK_ENABLE, 1),
        (r::DPP_TOP0_DPP_CONTROL_DPP_CLOCK_ENABLE, 1),
    ])?;
    opp.update(&[(r::OPP_PIPE0_OPP_PIPE_CONTROL_OPP_PIPE_CLOCK_EN, 1)])?;
    otg.update(&[
        (r::ODM0_OPTC_INPUT_CLOCK_CONTROL_OPTC_INPUT_CLK_EN, 1),
        (r::ODM0_OPTC_INPUT_CLOCK_CONTROL_OPTC_INPUT_CLK_GATE_DIS, 1),
        (r::OTG0_OTG_CLOCK_CONTROL_OTG_CLOCK_EN, 1),
        (r::OTG0_OTG_CLOCK_CONTROL_OTG_CLOCK_GATE_DIS, 1),
        (
            r::OTG0_OTG_GLOBAL_CONTROL2_OTG_MASTER_UPDATE_LOCK_SEL,
            route.otg.into(),
        ),
    ])?;

    pipe.set(&[
        (r::HUBP0_DCSURF_TILING_CONFIG_DIM_TYPE, DIM_2D),
        (r::HUBP0_DCHUBP_REQ_SIZE_CONFIG_CHUNK_SIZE, CHUNK_8K),
        (r::HUBP0_DCHUBP_REQ_SIZE_CONFIG_MIN_CHUNK_SIZE, MIN_CHUNK_1K),
        (r::HUBP0_DCHUBP_REQ_SIZE_CONFIG_C_CHUNK_SIZE_C, CHUNK_8K),
        (
            r::HUBP0_DCHUBP_REQ_SIZE_CONFIG_C_MIN_CHUNK_SIZE_C,
            MIN_CHUNK_1K,
        ),
        (r::HUBPREQ0_DCN_EXPANSION_MODE_DRQ_EXPANSION_MODE, 2),
        (r::HUBPREQ0_DCN_EXPANSION_MODE_PRQ_EXPANSION_MODE, 1),
        (r::HUBPREQ0_DCN_EXPANSION_MODE_MRQ_EXPANSION_MODE, 1),
        (r::HUBPREQ0_DCN_EXPANSION_MODE_CRQ_EXPANSION_MODE, 1),
    ])?;
    // Gating forgets which interrupts the hub raises.
    pipe.update(&[(
        r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_MASK,
        1,
    )])?;
    pipe.set(&[
        (
            r::HUBPREQ0_DST_Y_DELTA_DRQ_LIMIT_DST_Y_DELTA_DRQ_LIMIT,
            0x3fff,
        ),
        (
            r::HUBPREQ0_PREFETCH_SETTINGS_DST_Y_PREFETCH,
            PREFETCH_QUARTERS,
        ),
        (
            r::HUBPREQ0_PREFETCH_SETTINGS_VRATIO_PREFETCH,
            ONE_LINE_A_LINE,
        ),
        (
            r::HUBPREQ0_PREFETCH_SETTINGS_C_VRATIO_PREFETCH_C,
            ONE_LINE_A_LINE,
        ),
        (r::HUBPREQ0_VBLANK_PARAMETERS_0_DST_Y_PER_VM_VBLANK, 4),
        (r::HUBPREQ0_VBLANK_PARAMETERS_0_DST_Y_PER_ROW_VBLANK, 15),
        (r::HUBPREQ0_NOM_PARAMETERS_4_DST_Y_PER_META_ROW_NOM_L, 0x80),
        (
            r::HUBPREQ0_DCN_SURF0_TTU_CNTL0_QOS_LEVEL_FIXED.of(r::HUBPREQ0_DCN_SURF1_TTU_CNTL0),
            QOS_FIXED,
        ),
    ])?;
    widen_buffer(bus, route.pipe)?;

    pipe.set(&[
        (r::CNVC_CFG0_FORMAT_CONTROL_FORMAT_EXPANSION_MODE, 1),
        (r::CNVC_CFG0_FORMAT_CONTROL_ALPHA_EN, 1),
        (r::CNVC_CFG0_FORMAT_CONTROL_FORMAT_CROSSBAR_R, 0),
        (r::CNVC_CFG0_FORMAT_CONTROL_FORMAT_CROSSBAR_G, 1),
        (r::CNVC_CFG0_FORMAT_CONTROL_FORMAT_CROSSBAR_B, 2),
        (r::CM0_CM_POST_CSC_CONTROL.whole(), 0),
        (r::CM0_CM_BIAS_CR_R.whole(), 0),
        (r::CM0_CM_BIAS_Y_G_CB_B.whole(), 0),
        (r::CM0_CM_GAMCOR_CONTROL.whole(), 0),
        (r::CM0_CM_DEALPHA.whole(), 0),
        (r::CM0_CM_HDR_MULT_COEF_CM_HDR_MULT_COEF, HDR_MULT_ONE),
        (r::CM0_CM_CONTROL.whole(), 0),
        (r::MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL, route.pipe.into()),
        (r::MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL, MPCC_BOT_NONE),
        (r::MPCC0_MPCC_OPP_ID_MPCC_OPP_ID, route.opp.into()),
        (
            r::MPCC0_MPCC_UPDATE_LOCK_SEL_MPCC_UPDATE_LOCK_SEL,
            route.opp.into(),
        ),
    ])?;
    opp.update(&[
        (r::MPC_OUT0_MUX_MPC_OUT_MUX, route.pipe.into()),
        (r::MPC_OUT0_MUX_MPC_OUT_RATE_CONTROL_DISABLE, 1),
    ])?;
    otg.update(&[
        (
            r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_SEG0_SRC_SEL,
            route.opp.into(),
        ),
        (r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT, 0),
    ])
}

/// 1.0 in the hdr multiplier's float format: a 6-bit exponent biased by 31
/// and a 12-bit mantissa.
const HDR_MULT_ONE: u32 = 31 << 12;

pub(crate) const SCALING_BYPASS: u32 = 0;
const RATIO_ONE: u32 = 1 << 24;

const VIEWPORT: [RegField; 2] = [
    r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH,
    r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
];

fn lay<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    size: [u32; 2],
    plane: Plane,
) -> Result<(), Error> {
    let pipe = route.on(bus).pipe;
    let sized = |[width, height]: [RegField; 2]| [(width, size[0]), (height, size[1])];
    pipe.write(r::HUBP0_DCSURF_PRI_VIEWPORT_START, 0)?;
    for reg in [
        r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION,
        r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_C,
        r::HUBP0_DCSURF_SEC_VIEWPORT_DIMENSION,
        r::HUBP0_DCSURF_SEC_VIEWPORT_DIMENSION_C,
    ] {
        pipe.set(&sized(VIEWPORT.map(|field| field.of(reg))))?;
    }
    pipe.update(&[(r::DSCL0_SCL_MODE_DSCL_MODE, SCALING_BYPASS)])?;
    pipe.set(&sized([
        r::DSCL0_RECOUT_SIZE_RECOUT_WIDTH,
        r::DSCL0_RECOUT_SIZE_RECOUT_HEIGHT,
    ]))?;
    pipe.set(&sized([
        r::DSCL0_MPC_SIZE_MPC_WIDTH,
        r::DSCL0_MPC_SIZE_MPC_HEIGHT,
    ]))?;
    flip(bus, route, plane)
}

/// The firmware leaves the scaler on at a ratio of one, which shifts the
/// picture a pixel right and a line down; amdgpu bypasses it there.
fn pass_through<P: Platform>(pipe: Bus<'_, P>) -> Result<(), Error> {
    let ratios = pipe.gets([
        r::DSCL0_SCL_HORZ_FILTER_SCALE_RATIO_SCL_H_SCALE_RATIO,
        r::DSCL0_SCL_VERT_FILTER_SCALE_RATIO_SCL_V_SCALE_RATIO,
    ])?;
    if ratios != [RATIO_ONE; 2] {
        return Ok(());
    }
    pipe.update(&[(r::DSCL0_SCL_MODE_DSCL_MODE, SCALING_BYPASS)])
}

const CRYSTAL_HZ: u64 = 100_000_000;

/// How long a request in the vertical blank may wait before it is urgent
/// (`MIN_TTU_VBLANK`), in hub cycles: from vstartup to the first line, less
/// the hub's urgent latency. The hub lets a memory clock switch begin in
/// the blank only when this is past its watermark for one.
fn ttu_in_blank(vstartup: u32, t: &Timing) -> Option<u32> {
    let window = u64::from(vstartup)
        .checked_mul(u64::from(t.h.total))?
        .checked_mul(HUB_HZ)?
        .checked_div(t.pixel_clock_hz.into())?;
    let most = r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL_MIN_TTU_VBLANK.get(u32::MAX);
    let ttu = window.saturating_sub(URGENT_CYCLES.into());
    Some(u32::try_from(ttu).unwrap_or(most).min(most))
}

/// How many lines a memory clock switch lasts, rounded up: the lines at a
/// frame's end in which a switch may not begin (`OTG_PSTATE_KEEPOUT_START`).
/// One begun there would run past vstartup, into the next frame's fetch.
fn switch_lines(t: &Timing) -> Option<u32> {
    let line = u64::from(t.h.total) * HUB_HZ;
    let lasts = u64::from(SWITCH_CYCLES) * u64::from(t.pixel_clock_hz);
    let lines = lasts.checked_next_multiple_of(line)?.checked_div(line)?;
    let most = u32::from(t.v.total.saturating_sub(1));
    Some(u32::try_from(lines).unwrap_or(most).min(most))
}

/// The hub's return buffer, 1344 KiB, in the 64 KiB segments it is shared
/// out by.
const RETURN_SEGMENTS: u32 = 1344 / 64;

/// Give `pipe`'s detile buffer every segment of the return buffer that the
/// compressed buffer and the other pipes do not hold, so that it rides out
/// a memory clock switch. It only grows, which takes at the pipe's next
/// vertical update with nothing to wait for.
fn widen_buffer<P: Platform>(bus: Bus<'_, P>, pipe: u8) -> Result<(), Error> {
    let size = r::DCHUBBUB_DET0_CTRL_DET0_SIZE;
    let mut others = bus.get(r::DCHUBBUB_COMPBUF_CTRL_COMPBUF_SIZE)?;
    for i in (0..PIPES as u8).filter(|&i| i != pipe) {
        others = others.saturating_add(bus.nth(i).get(size)?);
    }
    let now = bus.nth(pipe).get(size)?;
    let free = RETURN_SEGMENTS
        .saturating_sub(others)
        .min(size.get(u32::MAX));
    if free > now {
        bus.nth(pipe).update(&[(size, free)])?;
    }
    Ok(())
}

/// On the wire: 8 a color, whatever the surface holds.
pub(crate) const PIXEL_BITS: u32 = 24;
pub(crate) const PIXEL_BYTES: u32 = 4;
const DEPTH_8BPC: u32 = 1;
const DITHER_TO_8BPC: [RegField; 4] = [
    r::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_SPATIAL_DITHER_EN,
    r::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_SPATIAL_DITHER_DEPTH,
    r::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_RGB_RANDOM_ENABLE,
    r::FMT0_FMT_BIT_DEPTH_CONTROL_FMT_HIGHPASS_RANDOM_ENABLE,
];
const _: () = assert!(DEPTH_8BPC == 1);
/// The stream's MSA says its pixels are RGB, 8 bits a color (MISC0).
const MSA_RGB_8BPC: u32 = 0x20;

pub(crate) fn timing_mode<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
) -> Result<Option<Mode>, Error> {
    let otg = route.on(bus).otg;
    Ok((otg.on(r::OTG0_OTG_CONTROL_OTG_MASTER_EN)?)
        .then(|| timing(otg))
        .flatten())
}

/// Whether the pipe scans a surface of its timing's active size, unscaled,
/// as `show_picture` lays one and the firmware's need not be.
pub(crate) fn unscaled<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<bool, Error> {
    let Way { otg, pipe, .. } = route.on(bus);
    let size = pipe.gets(VIEWPORT)?;
    Ok(pipe.get(r::DSCL0_SCL_MODE_DSCL_MODE)? == SCALING_BYPASS
        && timing(otg).is_some_and(|mode| size == active(&mode)))
}

fn active(mode: &Mode) -> [u32; 2] {
    [mode.timing.h.active, mode.timing.v.active].map(u32::from)
}

pub(crate) fn picture<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<Picture, Error> {
    let Way { opp, pipe, .. } = route.on(bus);
    let black = opp.on(r::DPG0_DPG_CONTROL_DPG_EN)?;
    let pending = opp.on(r::DPG0_DPG_STATUS_DPG_DOUBLE_BUFFER_PENDING)?;
    let blank = pipe.on(r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN)?;
    Ok(match (black, blank) {
        (false, false) => Picture::Live,
        (true, true) if !pending => Picture::Blanked,
        _ => Picture::Partial,
    })
}

pub(crate) fn stream_on<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<bool, Error> {
    let on = route.on(bus).fe.gets([
        r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE,
        r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE,
    ])?;
    Ok(!on.contains(&0))
}

/// `mc_fb_base` is the GPU framebuffer aperture base (`MMMC_VM_FB_LOCATION_BASE << 24`),
/// used to translate the surface's address into a VRAM byte offset.
pub(crate) fn lit_display<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    mc_fb_base: u64,
    vram_size: u64,
) -> Option<(Display, Scan)> {
    need(display_live(bus, route))?;
    let Way { otg, pipe, .. } = route.on(bus);
    let Mode {
        timing,
        hsync_low,
        vsync_low,
    } = timing(otg)?;
    let divided = otg.get(r::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR);
    let step_pixels = step_pixels(divided.ok()?)?;

    let display = Display {
        surface: pipe_surface(pipe, mc_fb_base, vram_size)?,
        timing,
        pipe: route.pipe,
        lit: true,
        hsync_low,
        vsync_low,
    };
    let row = u64::from(timing.h.total);
    let frame = row * u64::from(timing.v.total);
    let first = u64::from(active_start(timing.v)?) * row + u64::from(active_start(timing.h)?);
    let [otg, pipe] = [otg, pipe].map(|part| move |reg| part.at(reg).ok());
    let [a, b, c, d] = CRC_WINDOWS.map(|[start, _]| otg(start.reg()));
    let scan = Scan {
        row: NonZeroU32::new(timing.h.total.into())?,
        frame: NonZeroU32::new(u32::try_from(frame).ok()?)?,
        from_first: u32::try_from(frame.checked_sub(first)?).ok()?,
        blank_line: u32::from(timing.v.total).checked_sub(timing.v.front_porch.into())?,
        active: [timing.h.active, timing.v.active],
        step_pixels,
        vstartup_src: *VSTARTUP_SRC.get(usize::from(route.otg))?,
        flip_src: *FLIP_SRC.get(usize::from(route.pipe))?,
        position: otg(r::OTG0_OTG_STATUS_POSITION)?,
        frames: otg(r::OTG0_OTG_STATUS_FRAME_COUNT)?,
        sync: otg(r::OTG0_OTG_GLOBAL_SYNC_STATUS)?,
        flipped: pipe(r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT)?,
        flip_control: pipe(r::HUBPREQ0_DCSURF_FLIP_CONTROL)?,
        crc_control: otg(r::OTG0_OTG_CRC_CNTL)?,
        crc_windows: [a?, b?, c?, d?],
        crc_red_green: otg(r::OTG0_OTG_CRC0_DATA_RG)?,
        crc_blue: otg(r::OTG0_OTG_CRC0_DATA_B)?,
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
        let line = r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT.get(word);
        let steps = r::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT.get(word);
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
        let frames =
            || r::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT.get(io.mmio_read32(self.frames));
        let before = frames();
        let line = r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT.get(io.mmio_read32(self.position));
        let counted = frames();
        let porch = line >= self.blank_line && before == counted;
        (counted + u32::from(porch)) % Self::BLANKS
    }

    pub fn watch_blanks<I: IrqIo>(&self, io: &I, on: bool) {
        let word = io.mmio_read32(self.sync);
        let word = r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_INT_EN.set(word, on.into());
        io.mmio_write32(
            self.sync,
            r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR.set(word, 1),
        );
    }

    pub(crate) fn watch_flips<I: IrqIo>(&self, io: &I) {
        let word = io.mmio_read32(self.flipped);
        let word = r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_INT_MASK.set(word, 1);
        io.mmio_write32(
            self.flipped,
            r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR.set(word, 1),
        );
    }

    pub fn watch_crc<I: IrqIo>(&self, io: &I, on: bool) {
        let control = io.mmio_read32(self.crc_control);
        if !on {
            let off = r::OTG0_OTG_CRC_CNTL_OTG_CRC_EN.set(control, 0);
            io.mmio_write32(self.crc_control, off);
            return;
        }
        let extents = self.active.iter().cycle();
        let windows = CRC_WINDOWS.iter().zip(self.crc_windows);
        for ((&[start, end], reg), &extent) in windows.zip(extents) {
            let word = start.set(io.mmio_read32(reg), 0);
            io.mmio_write32(reg, end.set(word, extent.into()));
        }
        let control = r::OTG0_OTG_CRC_CNTL_OTG_CRC_CONT_EN.set(control, 1);
        let control = r::OTG0_OTG_CRC_CNTL_OTG_CRC0_SELECT.set(control, CRC_EITHER_WINDOW);
        io.mmio_write32(
            self.crc_control,
            r::OTG0_OTG_CRC_CNTL_OTG_CRC_EN.set(control, 1),
        );
    }

    pub fn crc<I: IrqIo>(&self, io: &I) -> [u16; 3] {
        let red_green = io.mmio_read32(self.crc_red_green);
        let blue = io.mmio_read32(self.crc_blue);
        [
            r::OTG0_OTG_CRC0_DATA_RG_CRC0_R_CR.get(red_green),
            r::OTG0_OTG_CRC0_DATA_RG_CRC0_G_Y.get(red_green),
            r::OTG0_OTG_CRC0_DATA_B_CRC0_B_CB.get(blue),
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
            io.mmio_write32(reg, clear.set(io.mmio_read32(reg), 1));
        }
        // Read after the clearing: a flip taken since is one this tells of,
        // and its interrupt then tells of it again, to a host that by then
        // waits on none.
        let control = io.mmio_read32(self.flip_control);
        r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING.get(control) == 0
    }

    /// What `event` says the display did, if it is one of its interrupts.
    /// It is acknowledged at the card, which raises no next one of its kind
    /// before that (`dal_irq_service_ack`).
    pub fn take<I: IrqIo>(&self, io: &I, event: &IrqEvent) -> Option<Seen> {
        if event.client_id != SOC15_IH_CLIENTID_DCE {
            return None;
        }
        struct IrqAck {
            seen: Seen,
            reg: RegAt,
            clear: RegField,
        }
        let ack = if event.src_id == self.vstartup_src {
            IrqAck {
                seen: Seen::Blank,
                reg: self.sync,
                clear: r::OTG0_OTG_GLOBAL_SYNC_STATUS_VSTARTUP_EVENT_CLEAR,
            }
        } else if event.src_id == self.flip_src {
            IrqAck {
                seen: Seen::Flip,
                reg: self.flipped,
                clear: r::HUBPREQ0_DCSURF_SURFACE_FLIP_INTERRUPT_SURFACE_FLIP_CLEAR,
            }
        } else {
            return None;
        };
        io.mmio_write32(ack.reg, ack.clear.set(io.mmio_read32(ack.reg), 1));
        Some(ack.seen)
    }
}

const AXES: [[RegField; 6]; 2] = [
    [
        r::OTG0_OTG_H_TOTAL_OTG_H_TOTAL,
        r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_START,
        r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_END,
        r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START,
        r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END,
        r::OTG0_OTG_H_SYNC_A_CNTL_OTG_H_SYNC_A_POL,
    ],
    [
        r::OTG0_OTG_V_TOTAL_OTG_V_TOTAL,
        r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_START,
        r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_END,
        r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_START,
        r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END,
        r::OTG0_OTG_V_SYNC_A_CNTL_OTG_V_SYNC_A_POL,
    ],
];

fn timing<P: Platform>(otg: Bus<'_, P>) -> Option<Mode> {
    let [h, v] = AXES.map(|fields| axis(otg.gets(fields).ok()?));
    let ((h, hsync_low), (v, vsync_low)) = (h?, v?);
    let pixel_clock_hz = pixel_clock(otg)?;
    Some(Mode {
        timing: Timing {
            pixel_clock_hz,
            h,
            v,
        },
        hsync_low,
        vsync_low,
    })
}

/// The generator counts from the start of the sync pulse, not of the active
/// area.
fn axis(held: [u32; 6]) -> Option<(Axis, bool)> {
    let [last, sync_start, sync_end, blank_start, blank_end, low] = held;
    let total = last.checked_add(1)?;
    let active = blank_start.checked_sub(blank_end)?;
    let front_porch = total.checked_sub(blank_start)?;
    blank_end.checked_sub(sync_end)?;
    need(sync_start == 0 && active != 0)?;
    let axis = Axis {
        total: u16::try_from(total).ok()?,
        active: u16::try_from(active).ok()?,
        front_porch: u16::try_from(front_porch).ok()?,
        sync: u16::try_from(sync_end).ok()?,
    };
    Some((axis, low != 0))
}

fn pixel_clock<P: Platform>(otg: Bus<'_, P>) -> Option<u32> {
    need(otg.on(r::OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE) == Ok(true))?;
    let [phase, modulo] = (otg.gets([r::DP_DTO0_PHASE.whole(), r::DP_DTO0_MODULO.whole()])).ok()?;
    let whole = otg
        .nth(0)
        .get(*DP_DTO_INT.get(usize::from(otg.nth))?)
        .ok()?;
    need(modulo != 0)?;
    let hz = u64::from(whole) * u64::from(modulo) + u64::from(phase);
    u32::try_from(hz).ok().filter(|&hz| hz != 0)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Plane {
    pub mc_addr: u64,
    pub pitch_bytes: u32,
    pub pixels: Pixels,
}

/// The hub's and pixel processor's code for a layout, and which source the
/// crossbar takes blue and red from: 2 is the lowest color and 3 the highest.
const fn told(pixels: Pixels) -> [u32; 3] {
    let [blue, red] = if pixels.red_low { [3, 2] } else { [2, 3] };
    [if pixels.deep { 10 } else { 8 }, blue, red]
}

const TOLD: [RegField; 3] = [
    r::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT,
    r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B,
    r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R,
];

fn pipe_surface<P: Platform>(pipe: Bus<'_, P>, mc_fb_base: u64, vram_size: u64) -> Option<Surface> {
    let turned = pipe.gets([
        r::HUBP0_DCSURF_SURFACE_CONFIG_ROTATION_ANGLE,
        r::HUBP0_DCSURF_SURFACE_CONFIG_H_MIRROR_EN,
        r::HUBP0_DCSURF_PRI_VIEWPORT_START.whole(),
    ]);
    need(turned.ok()? == [0; 3])?;
    let held = pipe.gets(TOLD).ok()?;
    need((FORMATS.iter()).any(|&(_, pixels)| told(pixels) == held))?;

    let [width, height] = pipe.gets(VIEWPORT).ok()?;
    // The pitch is held in pixels, less one. Rows closer than they are wide
    // would run past what the pitch says the surface takes.
    let pitch_pixels = pipe.get(r::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH).ok()? + 1;
    need(width != 0 && height != 0 && width <= pitch_pixels)?;

    let address = pipe.gets([
        r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS.whole(),
        r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
    ]);
    let surface = Surface {
        vram_offset: join(address.ok()?).checked_sub(mc_fb_base)?,
        pitch_bytes: pitch_pixels * PIXEL_BYTES,
        width: u16::try_from(width).ok()?,
        height: u16::try_from(height).ok()?,
    };
    let end = surface.vram_offset.checked_add(surface.bytes())?;
    need(end <= vram_size)?;
    Some(surface)
}

/// The low address is written last, as it is the flip. All of it is under
/// one lock, so no frame reads one surface as another.
pub(crate) fn flip<P: Platform>(bus: Bus<'_, P>, route: Route, plane: Plane) -> Result<(), Error> {
    let Way { otg, opp, pipe, .. } = route.on(bus);
    let Plane {
        mc_addr,
        pitch_bytes,
        pixels,
    } = plane;
    // The pitch is held in pixels, less one.
    let pitch = r::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH;
    let less_one = Some(pitch_bytes)
        .filter(|b| b.is_multiple_of(PIXEL_BYTES))
        .and_then(|b| (b / PIXEL_BYTES).checked_sub(1))
        .filter(|&less_one| less_one <= pitch.get(u32::MAX))
        .ok_or(ErrorKind::InvalidArgument.at("a pitch in pixels", route.pipe, pitch_bytes))?;
    let [format, blue, red] = told(pixels);
    let [lo, hi] = split(mc_addr);

    pipe.update(&[
        (r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_TYPE, 0),
        (
            r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_MODE_FOR_STEREOSYNC,
            0,
        ),
        (
            r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_IN_STEREOSYNC,
            0,
        ),
    ])?;
    at_one_blank(otg, || {
        pipe.set(&[
            (pitch, less_one),
            (r::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT, format),
            (r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_Y_G, 1),
            (r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B, blue),
            (r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R, red),
            (
                r::CNVC_CFG0_CNVC_SURFACE_PIXEL_FORMAT_CNVC_SURFACE_PIXEL_FORMAT,
                format,
            ),
        ])?;
        opp.set(&DITHER_TO_8BPC.map(|field| (field, pixels.deep.into())))?;
        pipe.set(&[
            (
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
                hi,
            ),
            (r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS.whole(), lo),
        ])
    })
}

/// A card that is gone reads as a flip still pending.
pub(crate) fn shows<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    mc_addr: u64,
) -> Result<bool, Error> {
    let pipe = route.on(bus).pipe;
    Ok(
        !pipe.on(r::HUBPREQ0_DCSURF_FLIP_CONTROL_SURFACE_FLIP_PENDING)?
            && split(mc_addr)
                == pipe.gets([
                    r::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE.whole(),
                    r::HUBPREQ0_DCSURF_SURFACE_EARLIEST_INUSE_HIGH_SURFACE_EARLIEST_INUSE_ADDRESS_HIGH,
                ])?,
    )
}

pub const CURSOR_SIDE: u16 = 64;

pub(crate) fn place(x: i32, y: i32, active: [u16; 2]) -> Option<([u32; 2], [u32; 2])> {
    let side = i32::from(CURSOR_SIDE);
    let [width, height] = active.map(i32::from);
    if x <= -side || y <= -side || x >= width || y >= height {
        return None;
    }
    let on = |at: i32| at.max(0).unsigned_abs();
    let over = |at: i32| at.min(0).unsigned_abs();
    Some(([on(x), on(y)], [over(x), over(y)]))
}

#[derive(Clone, Copy)]
pub(crate) struct CursorImage {
    pub mc_addr: u64,
    pub at: [u32; 2],
    pub hot: [u32; 2],
}

pub(crate) fn cursor<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    shown: Option<CursorImage>,
) -> Result<(), Error> {
    let pipe = route.on(bus).pipe;
    let lock = (CURSOR_LOCK.get(usize::from(route.opp))).ok_or(ErrorKind::Unsupported.at(
        "a cursor lock",
        route.opp,
        0u8,
    ))?;
    let lock = r::CUR_VUPDATE_LOCK_SET0_CUR_VUPDATE_LOCK_SET.of(*lock);
    // The cursor joins the surface after its degamma, so it is decoded the same way.
    let degamma = pipe.gets([
        r::CNVC_CFG0_PRE_DEGAM_PRE_DEGAM_MODE,
        r::CNVC_CFG0_PRE_DEGAM_PRE_DEGAM_SELECT,
    ])?;
    let srgb = degamma == [1, 0];
    let mode = r::CURSOR_MODE_COLOR_PRE_MULTIPLIED_ALPHA;
    bus.set(&[(lock, 1)])?;
    if let Some(CursorImage {
        mc_addr,
        at: [x, y],
        hot: [hot_x, hot_y],
    }) = shown
    {
        let side = u32::from(CURSOR_SIDE);
        let [lo, hi] = split(mc_addr);
        pipe.set(&[
            (
                r::CURSOR0_0_CURSOR_SURFACE_ADDRESS_HIGH_CURSOR_SURFACE_ADDRESS_HIGH,
                hi,
            ),
            (r::CURSOR0_0_CURSOR_SURFACE_ADDRESS.whole(), lo),
            (r::CURSOR0_0_CURSOR_SIZE_CURSOR_WIDTH, side),
            (r::CURSOR0_0_CURSOR_SIZE_CURSOR_HEIGHT, side),
            (r::CURSOR0_0_CURSOR_POSITION_CURSOR_X_POSITION, x),
            (r::CURSOR0_0_CURSOR_POSITION_CURSOR_Y_POSITION, y),
            (r::CURSOR0_0_CURSOR_HOT_SPOT_CURSOR_HOT_SPOT_X, hot_x),
            (r::CURSOR0_0_CURSOR_HOT_SPOT_CURSOR_HOT_SPOT_Y, hot_y),
            (r::CURSOR0_0_CURSOR_DST_OFFSET.whole(), 0),
            (r::HUBPREQ0_CURSOR_SETTINGS_CURSOR0_CHUNK_HDL_ADJUST, 3),
        ])?;
    }
    let on = u32::from(shown.is_some());
    pipe.set(&[
        (r::CURSOR0_0_CURSOR_CONTROL_CURSOR_ENABLE, on),
        (r::CURSOR0_0_CURSOR_CONTROL_CURSOR_MODE, mode),
        (
            r::CURSOR0_0_CURSOR_CONTROL_CURSOR_PITCH,
            r::CURSOR_PITCH_64_PIXELS,
        ),
        (
            r::CURSOR0_0_CURSOR_CONTROL_CURSOR_LINES_PER_CHUNK,
            r::CURSOR_LINE_PER_CHUNK_8,
        ),
        (r::CM_CUR0_CURSOR0_CONTROL_CUR0_ENABLE, on),
        (r::CM_CUR0_CURSOR0_CONTROL_CUR0_MODE, mode),
        (r::CM_CUR0_CURSOR0_CONTROL_CUR0_ROM_EN, srgb.into()),
        // As the firmware leaves them; amdgpu never changes them.
        (r::CM_CUR0_CURSOR0_CONTROL_CUR0_PIX_INV_MODE, 1),
        (r::CM_CUR0_CURSOR0_CONTROL_CUR0_PIXEL_ALPHA_MOD_EN, 1),
    ])?;
    bus.set(&[(lock, 0)])
}

/// The slowest the display and pipe clocks may run for `pixel_hz`, in MHz:
/// a pixel a cycle, with 0.38 % for the spread of the clock they are
/// divided from and 1 % for its ramping.
pub(crate) fn display_clock_mhz(pixel_hz: u32) -> u16 {
    let hz = u64::from(pixel_hz) * 10_038 * 101;
    u16::try_from(hz.div_ceil(10_000 * 100 * 1_000_000)).unwrap_or(u16::MAX)
}

const MIN_H_BLANK: u16 = 32;
const MIN_V_BLANK: u16 = 3;
const MIN_H_SYNC: u16 = 4;
const MIN_V_SYNC: u16 = 1;

const STREAM_OFF_AT_BLANK: u32 = 2;
const OTG_OFF_AT_BLANK: u32 = 2;
/// A displayport's timing generator starts with its stream
/// (`optc1_program_timing`).
const START_AT_STREAM: u32 = 1;
const DIG_FIFO_HALF: u32 = 7;
const STREAM_N: u32 = 0x8000;
const BLANK_POLLS: u32 = 10_200;
const STREAM_IDLE_MS: u32 = 60;

// `TEST_PATTERN_MODE_HORIZONTALBARS` with zero colors outputs solid black.
pub(crate) const DPG_SOLID_BLACK: u32 = 4;

const PIPE_BLANK: [(RegField, u32); 2] = [
    (r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN, 1),
    (r::HUBP0_DCHUBP_CNTL_HUBP_TTU_DISABLE, 0),
];

pub(crate) fn validate_timing(route: Route, mode: &Mode) -> Result<(), Error> {
    timing_plan(route, mode).map(|_| ())
}

pub(crate) async fn start_timing<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    mode: &Mode,
) -> Result<(), Error> {
    let plan = timing_plan(route, mode)?;
    let Way { otg, opp, pipe, .. } = route.on(bus);
    rest(bus, route).await?;
    for &RegWrite { reg, mask, word } in plan.as_slice() {
        let kept = bus.read(reg)? & !mask;
        bus.write(reg, kept | word)?;
    }
    pipe.update(&PIPE_BLANK)?;
    black(opp, active(mode))?;
    // The global sync generator runs first, as `optc401_enable_crtc` has it.
    otg.update(&[
        (r::VTG0_CONTROL_VTG0_ENABLE, 1),
        (r::OTG0_OTG_CONTROL_OTG_START_POINT_CNTL, START_AT_STREAM),
        (r::OTG0_OTG_CONTROL_OTG_DISABLE_POINT_CNTL, OTG_OFF_AT_BLANK),
        (r::OTG0_OTG_CONTROL_OTG_MASTER_EN, 1),
    ])
}

pub(crate) async fn stop_timing<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<(), Error> {
    let otg = route.on(bus).otg;
    otg.update(&[
        (r::OTG0_OTG_CONTROL_OTG_DISABLE_POINT_CNTL, OTG_OFF_AT_BLANK),
        (r::OTG0_OTG_CONTROL_OTG_MASTER_EN, 0),
        (r::VTG0_CONTROL_VTG0_ENABLE, 0),
    ])?;
    let state = r::OTG0_OTG_CONTROL_OTG_CURRENT_MASTER_EN_STATE;
    wait(&otg, state, 0, 10, 15_000).await?;
    wait(&otg, r::OTG0_OTG_CLOCK_CONTROL_OTG_BUSY, 0, 1, 150_000).await
}

pub(crate) async fn blank_picture<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<(), Error> {
    let Way { otg, opp, pipe, .. } = route.on(bus);
    black(opp, active(&timing(otg).ok_or(no_timing(route))?))?;
    let pending = r::DPG0_DPG_STATUS_DPG_DOUBLE_BUFFER_PENDING;
    wait(&opp, pending, 0, 10, BLANK_POLLS).await?;
    // Let one full black frame scan out before the stream can be cut.
    let count = r::OTG0_OTG_STATUS_FRAME_COUNT_OTG_FRAME_COUNT;
    let before = otg.get(count)?;
    wait_until(
        &otg,
        count,
        (10, BLANK_POLLS),
        "a display frame to complete",
        before.wrapping_add(1),
        |got| got != before,
    )
    .await?;
    let idle = r::HUBP0_DCHUBP_CNTL_HUBP_NO_OUTSTANDING_REQ;
    wait(&pipe, idle, 1, 1, 100_000).await?;
    pipe.update(&PIPE_BLANK)
}

pub(crate) fn show_picture<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    plane: Plane,
) -> Result<(), Error> {
    let Way { otg, opp, pipe, .. } = route.on(bus);
    let mode = timing(otg).ok_or(no_timing(route))?;
    lay(bus, route, active(&mode), plane)?;
    pipe.update(&[(r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN, 0)])?;
    opp.set(&[
        (r::DPG0_DPG_CONTROL.whole(), 0),
        (r::DPG0_DPG_COLOUR_R_CR.whole(), 0),
        (r::DPG0_DPG_COLOUR_G_Y.whole(), 0),
        (r::DPG0_DPG_COLOUR_B_CB.whole(), 0),
        (r::DPG0_DPG_RAMP_CONTROL.whole(), 0),
    ])
}

pub(crate) async fn start_stream<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
    mode: &Mode,
    link_mbps: u32,
) -> Result<(), Error> {
    let (attributes, m) = stream_plan(route, mode, link_mbps)?;
    let Way { be, fe, .. } = route.on(bus);
    if let Some(&symclk) = SYMCLK.get(usize::from(route.fe)) {
        bus.update(&[
            (
                r::SYMCLKA_CLOCK_ENABLE_SYMCLKA_FE_SRC_SEL.of(symclk),
                route.be.into(),
            ),
            (r::SYMCLKA_CLOCK_ENABLE_SYMCLKA_FE_EN.of(symclk), 1),
        ])?;
    }
    be.update(&[(
        r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT,
        1u32 << (route.fe & 31),
    )])?;
    fe.update(&[
        (
            r::DIG0_STREAM_MAPPER_CONTROL_DIG_STREAM_LINK_TARGET,
            route.be.into(),
        ),
        (r::DIG0_DIG_FE_CNTL_DIG_SOURCE_SELECT, route.otg.into()),
        (r::DIG0_DIG_FE_CLK_CNTL_DIG_FE_MODE, DIG_MODE_DP),
        (r::DIG0_DIG_FE_CLK_CNTL_DIG_FE_CLK_EN, 1),
        (r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE, 1),
    ])?;
    fe.set(&attributes)?;

    fe.update(&[(r::DP0_DP_VID_TIMING_DP_VID_M_N_GEN_EN, 0)])?;
    fe.set(&[(r::DP0_DP_VID_N_DP_VID_N, STREAM_N), m])?;
    fe.update(&[(r::DP0_DP_VID_TIMING_DP_VID_M_N_GEN_EN, 1)])?;

    stream_off(&fe, 5_000).await?;
    step::pause_us(bus.p, 10).await;
    fe.update(&[(r::DP0_DP_STEER_FIFO_DP_STEER_FIFO_RESET, 0)])?;
    fe.update(&[
        (r::DP0_DP_STEER_FIFO_DP_STEER_FIFO_ENABLE, 1),
        (r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE, 1),
        (
            r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_DIS_DEFER,
            STREAM_OFF_AT_BLANK,
        ),
    ])?;
    step::pause_us(bus.p, 200).await;

    fe.update(&[(
        r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_READ_START_LEVEL,
        DIG_FIFO_HALF,
    )])?;
    for level in [1, 0] {
        fe.update(&[(r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_RESET, level)])?;
        let done = r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_RESET_DONE;
        wait(&fe, done, level, 10, 5_000).await?;
    }
    fe.update(&[(r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_ENABLE, 1)])?;
    step::pause_us(bus.p, 100).await;
    fe.update(&[(r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE, 1)])
}

pub(crate) async fn stop_stream<P: Platform>(bus: Bus<'_, P>, route: Route) -> Result<(), Error> {
    let fe = route.on(bus).fe;
    if !fe.on(r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE)? {
        return Ok(());
    }
    fe.update(&[(
        r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_DIS_DEFER,
        STREAM_OFF_AT_BLANK,
    )])?;
    stream_off(&fe, BLANK_POLLS).await?;
    // Sinks need 60 ms on the idle pattern (`dce110_blank_stream`).
    step::pause_us(bus.p, STREAM_IDLE_MS * 1000).await;
    Ok(())
}

pub(crate) fn disable_stream_encoder<P: Platform>(
    bus: Bus<'_, P>,
    route: Route,
) -> Result<(), Error> {
    let Way { be, fe, .. } = route.on(bus);
    fe.write(r::DP0_DP_SEC_CNTL, 0)?;
    fe.update(&[
        (r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_ENABLE, 0),
        (r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE, 0),
        (r::DIG0_DIG_FE_CLK_CNTL_DIG_FE_CLK_EN, 0),
    ])?;
    let source = r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT;
    let kept = be.get(source)? & !(1u32 << (route.fe & 31));
    be.update(&[(source, kept)])?;
    if let Some(&symclk) = SYMCLK.get(usize::from(route.fe)) {
        bus.update(&[(r::SYMCLKA_CLOCK_ENABLE_SYMCLKA_FE_EN.of(symclk), 0)])?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct RegWrite {
    reg: Reg,
    mask: u32,
    word: u32,
}

fn timing_plan(route: Route, mode: &Mode) -> Result<List<RegWrite, 48>, Error> {
    let g = Geometry::of(mode)?;
    let to = mode.timing;
    let refused = |what| ErrorKind::InvalidArgument.at(what, to.pixel_clock_hz, 0u8);
    let fetch = Fetch::of(&to, &g).ok_or(refused("a fetch the pipe can schedule"))?;
    let int = *(DP_DTO_INT.get(usize::from(route.otg))).ok_or(refused("a timing generator"))?;
    // Those of the fetch's lines before the vertical sync run into the
    // front porch.
    let early = fetch
        .vstartup
        .saturating_sub(g.v.blank_end)
        .saturating_sub(1);

    let mut plan = List::new(RegWrite {
        reg: r::OTG0_OTG_CONTROL,
        mask: 0,
        word: 0,
    });
    // A register written whole, or only the fields named, keeping the rest.
    let mut put = |nth, whole: bool, fields: &[(RegField, u32)]| {
        words(fields)
            .try_for_each(|w| {
                need(w.fits())?;
                need(plan.push(RegWrite {
                    reg: w.reg.nth(nth)?,
                    mask: if whole { u32::MAX } else { w.mask() },
                    word: w.over(0),
                }))
            })
            .ok_or(refused("a value its display register field holds"))
    };
    let (new, kept) = (true, false);
    let Route { otg, pipe, .. } = route;

    put(
        otg,
        new,
        &[
            (r::DP_DTO0_MODULO.whole(), DPREFCLK_HZ),
            (r::DP_DTO0_PHASE.whole(), to.pixel_clock_hz % DPREFCLK_HZ),
        ],
    )?;
    put(0, kept, &[(int, to.pixel_clock_hz / DPREFCLK_HZ)])?;
    put(
        otg,
        kept,
        &[
            (r::OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE, 1),
            (r::OTG0_PIXEL_RATE_CNTL_PIPE0_DTO_SRC_SEL, 1),
        ],
    )?;
    let axes = [(&g.h, mode.hsync_low), (&g.v, mode.vsync_low)];
    for ([last, sync_start, sync_end, blank_start, blank_end, low], (a, is_low)) in
        AXES.into_iter().zip(axes)
    {
        put(
            otg,
            new,
            &[
                (last, a.last),
                (sync_start, 0),
                (sync_end, a.sync_end),
                (blank_start, a.blank_start),
                (blank_end, a.blank_end),
            ],
        )?;
        put(otg, kept, &[(low, is_low.into())])?;
    }
    put(
        otg,
        kept,
        &[
            (r::VTG0_CONTROL_VTG0_FP2, early),
            (r::VTG0_CONTROL_VTG0_VCOUNT_INIT, g.v.blank_start),
            (r::VTG0_CONTROL_VTG0_ENABLE, 0),
        ],
    )?;
    put(
        otg,
        new,
        &[
            (r::OTG0_OTG_VSTARTUP_PARAM_VSTARTUP_START, fetch.vstartup),
            (
                r::OTG0_OTG_VUPDATE_PARAM_VUPDATE_OFFSET,
                u32::from(to.h.total).div_ceil(4),
            ),
            (r::OTG0_OTG_VUPDATE_PARAM_VUPDATE_WIDTH, VUPDATE_PIXELS),
            (r::OTG0_OTG_VREADY_PARAM_VREADY_OFFSET, VREADY_PIXELS),
        ],
    )?;
    put(
        otg,
        kept,
        &[(
            r::OTG0_OTG_PSTATE_REGISTER_OTG_PSTATE_KEEPOUT_START,
            fetch.keepout,
        )],
    )?;
    let line = fetch.cycles(fetch.swath, 0)?;
    let request = fetch.cycles(REQUEST_PIXELS, 10)?;
    put(
        pipe,
        new,
        &[
            (
                r::HUBPREQ0_REF_FREQ_TO_PIX_FREQ_REF_FREQ_TO_PIX_FREQ,
                fetch.cycles(1, 19)?,
            ),
            (
                r::HUBPREQ0_BLANK_OFFSET_0_REFCYC_H_BLANK_END,
                fetch.cycles(g.h.blank_end, 0)?,
            ),
            (r::HUBPREQ0_BLANK_OFFSET_0_DLG_V_BLANK_END, g.v.blank_end),
            (
                r::HUBPREQ0_BLANK_OFFSET_1_MIN_DST_Y_NEXT_START,
                fetch.next_start,
            ),
            (
                r::HUBPREQ0_DST_DIMENSIONS_REFCYC_PER_HTOTAL,
                fetch.cycles(to.h.total.into(), 8)?,
            ),
            (
                r::HUBPREQ0_DST_AFTER_SCALER_REFCYC_X_AFTER_SCALER,
                fetch.cycles(X_AFTER_SCALER_PIXELS, 0)?,
            ),
            (
                r::HUBPREQ0_PER_LINE_DELIVERY_REFCYC_PER_LINE_DELIVERY_L,
                line,
            ),
            (
                r::HUBPREQ0_PER_LINE_DELIVERY_PRE_REFCYC_PER_LINE_DELIVERY_PRE_L,
                line,
            ),
            (
                r::HUBPREQ0_DCN_SURF0_TTU_CNTL0_REFCYC_PER_REQ_DELIVERY,
                request,
            ),
            (r::HUBPREQ0_DCN_SURF0_TTU_CNTL0_QOS_LEVEL_FIXED, QOS_FIXED),
            (
                r::HUBPREQ0_DCN_SURF0_TTU_CNTL1_REFCYC_PER_REQ_DELIVERY_PRE,
                request,
            ),
            (
                r::HUBPREQ0_DCN_TTU_QOS_WM_QOS_LEVEL_HIGH_WM,
                fetch.cycles(4 * u32::from(to.h.total), 0)?,
            ),
            (r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL_MIN_TTU_VBLANK, fetch.ttu),
            (r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL_QOS_LEVEL_FLIP, QOS_FLIP),
        ],
    )?;
    put(
        0,
        new,
        &[
            (r::DCHUBBUB_ARB_FRAC_URG_BW_NOM_A.whole(), fetch.share),
            (r::DCHUBBUB_ARB_FRAC_URG_BW_NOM_B.whole(), fetch.share),
            (r::DCHUBBUB_ARB_FRAC_URG_BW_FLIP_A.whole(), fetch.share),
            (r::DCHUBBUB_ARB_FRAC_URG_BW_FLIP_B.whole(), fetch.share),
        ],
    )?;
    Ok(plan)
}

type Set = (RegField, u32);

fn stream_plan(route: Route, mode: &Mode, link_mbps: u32) -> Result<([Set; 12], Set), Error> {
    let g = Geometry::of(mode)?;
    let Timing {
        pixel_clock_hz,
        h,
        v,
    } = mode.timing;
    let refused = |what| ErrorKind::InvalidArgument.at(what, pixel_clock_hz, route.fe);
    let attributes = [
        (
            r::DP0_DP_PIXEL_FORMAT_UNCOMPRESSED_COMPONENT_DEPTH,
            DEPTH_8BPC,
        ),
        (r::DP0_DP_MSA_COLORIMETRY_DP_MSA_MISC0, MSA_RGB_8BPC),
        (r::DP0_DP_MSA_TIMING_PARAM1_DP_MSA_HTOTAL, h.total.into()),
        (r::DP0_DP_MSA_TIMING_PARAM1_DP_MSA_VTOTAL, v.total.into()),
        (r::DP0_DP_MSA_TIMING_PARAM2_DP_MSA_HSTART, g.h.blank_end),
        (r::DP0_DP_MSA_TIMING_PARAM2_DP_MSA_VSTART, g.v.blank_end),
        (r::DP0_DP_MSA_TIMING_PARAM3_DP_MSA_HSYNCWIDTH, h.sync.into()),
        (
            r::DP0_DP_MSA_TIMING_PARAM3_DP_MSA_HSYNCPOLARITY,
            mode.hsync_low.into(),
        ),
        (r::DP0_DP_MSA_TIMING_PARAM3_DP_MSA_VSYNCWIDTH, v.sync.into()),
        (
            r::DP0_DP_MSA_TIMING_PARAM3_DP_MSA_VSYNCPOLARITY,
            mode.vsync_low.into(),
        ),
        (r::DP0_DP_MSA_TIMING_PARAM4_DP_MSA_HWIDTH, h.active.into()),
        (r::DP0_DP_MSA_TIMING_PARAM4_DP_MSA_VHEIGHT, v.active.into()),
    ];
    if !words(&attributes).all(|word| word.fits()) {
        return Err(refused("a value its display register field holds"));
    }
    let sym_hz = u64::from(link_mbps).saturating_mul(100_000);
    let m = u64::from(pixel_clock_hz)
        .saturating_mul(u64::from(STREAM_N))
        .checked_div(sym_hz)
        .and_then(|m| u32::try_from(m).ok())
        .map(|m| (r::DP0_DP_VID_M_DP_VID_M, m))
        .filter(|(field, m)| *m <= field.get(u32::MAX))
        .ok_or(refused("a stream the link carries"))?;
    Ok((attributes, m))
}

/// When and how fast a pipe fetches a surface its mode's active size, as
/// amdgpu's mode library schedules one linear 8-bit plane on a navi 48
/// (`rq_dlg_get_dlg_reg`, its values read off the card under amdgpu at three
/// modes): times are in the hub's cycles.
struct Fetch {
    pixel_hz: u64,
    /// The lines before the frame's first that its fetch begins.
    vstartup: u32,
    /// The earliest the next frame's fetch may begin, in quarter lines.
    next_start: u32,
    /// The pixels a line's fetch delivers: its row, in whole requests.
    swath: u32,
    /// How long a request in the blank waits before it is urgent.
    ttu: u32,
    /// The lines at a frame's end in which a memory clock switch may not begin.
    keepout: u32,
    /// The thousandths of the hub's urgent bandwidth the fetch takes.
    share: u32,
}

/// The display reference clock the pixel rate is a fraction of
/// (`dcn401_clk_mgr_construct`).
const DPREFCLK_HZ: u32 = 720_000_000;
/// The longest a frame's fetch may begin before it, as the mode library
/// defaults a blank (`vblank_nom_default_us`), and the latest it may begin.
const VSTARTUP_MOST_US: u64 = 668;
const VSTARTUP_MOST: u32 = 1023;
/// A request fetches 256 bytes: 64 pixels.
const REQUEST_PIXELS: u32 = 64;
/// How long the pipe's own stages take, in pixels: with the display and pipe
/// clocks a pixel a cycle (`display_clock_mhz`), the same at every rate.
const X_AFTER_SCALER_PIXELS: u32 = 218;
const VUPDATE_PIXELS: u32 = 108;
const VREADY_PIXELS: u32 = 150;
/// The bytes a second the hub's urgent bandwidth carries, as a 1080p plane's
/// share of it says (60 thousandths).
const URGENT_BYTES_A_SECOND: u64 = 8_640_000_000;

impl Fetch {
    fn of(t: &Timing, g: &Geometry) -> Option<Self> {
        let pixel_hz = u64::from(t.pixel_clock_hz);
        let htotal = u64::from(t.h.total);
        let most = (VSTARTUP_MOST_US.checked_mul(pixel_hz)?)
            .checked_div(htotal.checked_mul(1_000_000)?)?;
        let vstartup = (g.v.blank)
            .min(u32::try_from(most).ok()?)
            .min(VSTARTUP_MOST + 1)
            .checked_sub(1)?;
        // The fetch, and two lines after it, fit between vstartup and the frame.
        need(vstartup.checked_mul(4)? >= PREFETCH_QUARTERS + 8)?;
        let next_start = (g.v.blank_start.checked_add(g.v.blank)?)
            .checked_sub(vstartup)?
            .checked_mul(4)?;
        let swath = u32::from(t.h.active).checked_next_multiple_of(REQUEST_PIXELS)?;
        let bytes = u64::from(swath).checked_mul(u64::from(PIXEL_BYTES))?;
        let bytes_a_second = bytes.checked_mul(pixel_hz)?.checked_div(htotal)?;
        let share = (bytes_a_second.checked_mul(1000)?).div_ceil(URGENT_BYTES_A_SECOND);
        Some(Self {
            pixel_hz,
            vstartup,
            next_start,
            swath,
            ttu: ttu_in_blank(vstartup, t)?,
            keepout: switch_lines(t)?,
            share: u32::try_from(share).ok()?.min(1000),
        })
    }

    /// `pixels` pixels' time in the hub's cycles, in 2^-`shift`.
    fn cycles(&self, pixels: u32, shift: u32) -> Result<u32, Error> {
        let cycles = (u64::from(pixels).checked_mul(HUB_HZ))
            .and_then(|c| c.checked_mul(1 << shift))
            .and_then(|c| c.checked_div(self.pixel_hz))
            .and_then(|c| u32::try_from(c).ok());
        cycles.ok_or(ErrorKind::InvalidArgument.at("a fetch the hub counts", pixels, shift))
    }
}

fn blank_end(a: Axis) -> Option<u16> {
    a.total.checked_sub(a.front_porch)?.checked_sub(a.active)
}

struct Geometry {
    h: Counts,
    v: Counts,
}

struct Counts {
    last: u32,
    blank: u32,
    blank_start: u32,
    blank_end: u32,
    sync_end: u32,
}

impl Geometry {
    fn of(mode: &Mode) -> Result<Self, Error> {
        let t = mode.timing;
        let h = Counts::of(
            t.h,
            [MIN_H_BLANK, MIN_H_SYNC],
            r::OTG0_OTG_H_TOTAL_OTG_H_TOTAL,
        );
        let v = Counts::of(
            t.v,
            [MIN_V_BLANK, MIN_V_SYNC],
            r::OTG0_OTG_V_TOTAL_OTG_V_TOTAL,
        );
        let refused = |axis: u8| {
            ErrorKind::InvalidArgument.at("a mode the timing generator counts", axis, 0u8)
        };
        Ok(Self {
            h: h.ok_or(refused(0))?,
            v: v.ok_or(refused(1))?,
        })
    }
}

impl Counts {
    fn of(a: Axis, [min_blank, min_sync]: [u16; 2], total: RegField) -> Option<Self> {
        let blank = a.total.checked_sub(a.active)?;
        let blank_end = blank_end(a)?;
        need(a.active != 0 && blank >= min_blank && a.sync >= min_sync && a.front_porch != 0)?;
        need(a.sync <= blank_end && u32::from(a.total) <= total.get(u32::MAX).checked_add(1)?)?;
        Some(Self {
            last: u32::from(a.total).checked_sub(1)?,
            blank: blank.into(),
            blank_start: a.total.checked_sub(a.front_porch)?.into(),
            blank_end: blank_end.into(),
            sync_end: a.sync.into(),
        })
    }
}

const LOCK_READS: u32 = 100;

fn at_one_blank<P: Platform>(
    otg: Bus<'_, P>,
    write: impl FnOnce() -> Result<(), Error>,
) -> Result<(), Error> {
    let hold = |on| {
        let lock = r::OTG0_OTG_MASTER_UPDATE_LOCK_OTG_MASTER_UPDATE_LOCK;
        otg.set(&[(lock, on)])
    };
    hold(1)?;
    let status = r::OTG0_OTG_MASTER_UPDATE_LOCK_UPDATE_LOCK_STATUS;
    let written = if (0..LOCK_READS).any(|_| otg.on(status) == Ok(true)) {
        write()
    } else {
        Err(ErrorKind::DisplayTimeout.at("the update lock held", otg.nth, 0u8))
    };
    hold(0)?;
    written
}

async fn wait<P: Platform>(
    bus: &Bus<'_, P>,
    field: RegField,
    want: u32,
    us: u32,
    polls: u32,
) -> Result<(), Error> {
    let what = "a display register field";
    wait_until(bus, field, (us, polls), what, want, |got| got == want).await
}

async fn wait_until<P: Platform>(
    bus: &Bus<'_, P>,
    field: RegField,
    (us, polls): (u32, u32),
    what: &'static str,
    want: u32,
    done: impl Fn(u32) -> bool,
) -> Result<(), Error> {
    let at = bus.at(field.reg())?;
    let read = || field.get(rreg32(bus.p, at));
    let budget = (us, us.saturating_mul(polls));
    match step::until(bus.p, Wait::Display, budget, read, done).await {
        Ok(_) => Ok(()),
        Err(read) => Err(ErrorKind::DisplayTimeout
            .at(what, at.dword(), read)
            .want(want)),
    }
}

fn black<P: Platform>(opp: Bus<'_, P>, [width, height]: [u32; 2]) -> Result<(), Error> {
    opp.set(&[
        (r::DPG0_DPG_DIMENSIONS_DPG_ACTIVE_WIDTH, width),
        (r::DPG0_DPG_DIMENSIONS_DPG_ACTIVE_HEIGHT, height),
        (r::DPG0_DPG_OFFSET_SEGMENT.whole(), 0),
        (r::DPG0_DPG_COLOUR_B_CB.whole(), 0),
        (r::DPG0_DPG_COLOUR_G_Y.whole(), 0),
        (r::DPG0_DPG_COLOUR_R_CR.whole(), 0),
    ])?;
    opp.update(&[
        (r::DPG0_DPG_CONTROL_DPG_EN, 1),
        (r::DPG0_DPG_CONTROL_DPG_MODE, DPG_SOLID_BLACK),
    ])
}

async fn stream_off<P: Platform>(fe: &Bus<'_, P>, polls: u32) -> Result<(), Error> {
    fe.update(&[(r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE, 0)])?;
    let status = r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_STATUS;
    wait(fe, status, 0, 10, polls).await?;
    fe.update(&[(r::DP0_DP_STEER_FIFO_DP_STEER_FIFO_RESET, 1)])
}

fn join([lo, hi]: [u32; 2]) -> u64 {
    let ([a, b, c, d], [e, f, g, h]) = (lo.to_le_bytes(), hi.to_le_bytes());
    u64::from_le_bytes([a, b, c, d, e, f, g, h])
}

/// An address as its low and high words.
pub(super) fn split(addr: u64) -> [u32; 2] {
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
    use super::super::super::ih::v7_0::PlatformIrqIo;
    use super::super::super::mem::VramAt;
    use super::super::super::mock::sink::Sink;
    use super::super::super::mock::{
        DMU_LIT, DMU_PHANTOM, DMU_WIPED, MOCK_MC_BASE, MOCK_VRAM_BYTES, MockPlatform,
        NAVI48_DISCOVERY, NAVI48_VBIOS,
    };
    use super::super::super::platform::block;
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

    struct Plugged {
        card: MockPlatform,
        ips: IpTable,
        connector: Connector,
    }

    fn plugged_into(read: &str, sink: Sink) -> Plugged {
        let card = card_as(read);
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let connector = connectors_of(NAVI48_VBIOS).unwrap()[2];
        card.plug(connector.aux.into(), connector.hpd, Some(sink));
        Plugged {
            card,
            ips: props.ips,
            connector,
        }
    }

    #[test]
    fn a_sink_is_read_over_aux_from_a_reset_and_after_the_firmware() {
        for read in [DMU_WIPED, DMU_LIT] {
            let monitor = Sink::monitor(Sink::edid_of(3));
            let Plugged {
                card,
                ips,
                connector,
            } = plugged_into(read, monitor.clone());
            let mut aux = block(&card, Aux::open(Bus::new(&card, &ips), &connector))
                .expect("the line is set up");
            let mut caps = [0; 12];
            block(&card, dp::aux::read(&mut aux, 0, &mut caps)).unwrap();
            assert_eq!(caps, [0x12, 0x0a, 0x84, 1, 1, 0, 1, 0x40, 2, 0, 2, 0]);
            let mut edid = [0; 4 * BLOCK];
            assert_eq!(
                block(&card, dp::edid::read(&mut aux, &mut edid)),
                Ok(3 * BLOCK)
            );
            assert_eq!(edid[..3 * BLOCK], monitor.edid[..]);
            block(&card, dp::aux::write(&mut aux, 0x600, &[2])).unwrap();
            let seen = card.sink(connector.aux.into()).unwrap();
            assert_eq!(seen.dpcd[&0x600], 2);
            assert_eq!(seen.seen[0], [0x90, 0, 0, 11]);
        }
    }

    #[test]
    fn an_engine_is_reset_only_as_it_is_turned_on() {
        for (read, resets) in [(DMU_WIPED, 1), (DMU_LIT, 0)] {
            let Plugged {
                card,
                ips,
                connector,
            } = plugged_into(read, Sink::monitor(vec![]));
            block(&card, Aux::open(Bus::new(&card, &ips), &connector)).unwrap();
            assert_eq!(card.aux_resets(connector.aux.into()), resets, "{read:.20}");
        }
    }

    #[test]
    fn a_sink_behind_the_engine_sees_what_it_would_asked_directly() {
        #[derive(Debug, PartialEq, Eq)]
        struct SinkRead {
            caps: [u8; 12],
            edid: [u8; 4 * BLOCK],
            len: Result<usize, Error>,
        }
        let mut sink = Sink::monitor(Sink::edid_of(3));
        sink.most = 7;
        sink.nacks = 2;
        sink.lost = 1;
        sink.garbled = 2;
        async fn read(aux: &mut impl Channel) -> SinkRead {
            let (mut caps, mut edid) = ([0; 12], [0; 4 * BLOCK]);
            let len = match dp::aux::read(aux, 0, &mut caps).await {
                Ok(()) => dp::edid::read(aux, &mut edid).await,
                Err(e) => Err(e),
            };
            SinkRead { caps, edid, len }
        }
        let mut direct = sink.clone();
        let asked = step::drive(read(&mut direct), || ());
        let Plugged {
            card,
            ips,
            connector,
        } = plugged_into(DMU_WIPED, sink);
        let mut aux = block(&card, Aux::open(Bus::new(&card, &ips), &connector)).unwrap();
        let through = block(&card, read(&mut aux));
        assert_eq!(through, asked);
        assert_eq!(asked.len, Ok(3 * BLOCK));
        let behind = card.sink(connector.aux.into()).unwrap();
        assert_eq!(behind.seen, direct.seen);
        let late = (behind.waited_us.checked_sub(direct.waited_us)).expect("as long as asked");
        assert!(late <= (behind.seen.len() as u64) * u64::from(AUX_POLL_US));
        assert!(direct.waited_us > 0);
    }

    #[test]
    fn an_engine_that_never_finishes_has_no_reply() {
        let Plugged {
            card,
            ips,
            connector,
        } = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let mut aux = block(&card, Aux::open(Bus::new(&card, &ips), &connector)).unwrap();
        let control = r::DP_AUX0_AUX_CONTROL.nth(connector.aux).unwrap();
        card.display_reg(control, |word| r::DP_AUX0_AUX_CONTROL_AUX_EN.set(word, 0));
        let silent = block(&card, dp::aux::read(&mut aux, 0, &mut [0; 1])).unwrap_err();
        assert_eq!(
            (silent.kind, silent.what),
            (ErrorKind::AuxFailed, "sink did not reply to an aux request")
        );
    }

    #[test]
    fn a_sink_whose_hot_plug_line_drops_is_not_asked_again() {
        let Plugged {
            card,
            ips,
            connector,
        } = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let detector = r::HPD0_DC_HPD_INT_STATUS.nth(connector.hpd).unwrap();
        card.display_reg(detector, |_| 0);
        let mut aux = block(&card, Aux::open(Bus::new(&card, &ips), &connector)).unwrap();
        let gone = block(&card, dp::aux::read(&mut aux, 0, &mut [0; 1])).unwrap_err();
        assert_eq!(
            (gone.kind, gone.what),
            (ErrorKind::AuxFailed, "sink unplugged")
        );
        assert!(card.sink(connector.aux.into()).unwrap().seen.is_empty());
    }

    #[test]
    fn an_engine_whose_registers_another_holds_is_busy() {
        let Plugged {
            card,
            ips,
            connector,
        } = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let arb = r::DP_AUX0_AUX_ARB_CONTROL.nth(connector.aux).unwrap();
        let held = r::DP_AUX0_AUX_ARB_CONTROL_AUX_REG_RW_CNTL_STATUS;
        card.display_reg(arb, |word| held.set(word, AUX_OTHER));
        let mut aux = block(&card, Aux::open(Bus::new(&card, &ips), &connector)).unwrap();
        let busy = block(&card, dp::aux::read(&mut aux, 0, &mut [0; 1])).unwrap_err();
        assert_eq!(
            (busy.kind, busy.what),
            (ErrorKind::AuxFailed, "aux channel was not free")
        );
        assert!(card.sink(connector.aux.into()).unwrap().seen.is_empty());
    }

    #[test]
    fn a_line_that_is_not_a_displayports_carries_no_aux() {
        let Plugged { card, ips, .. } = plugged_into(DMU_WIPED, Sink::monitor(vec![]));
        let hdmi = connectors_of(NAVI48_VBIOS).unwrap()[3];
        let refused = block(&card, Aux::open(Bus::new(&card, &ips), &hdmi))
            .err()
            .map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::Unsupported));
    }

    #[test]
    fn a_detector_is_watched_for_one_connector_alone() {
        let card = MockPlatform::new(false, false);
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        let board = connectors_of(NAVI48_VBIOS).unwrap();
        assert!(plugs(Bus::new(&card, &props.ips), &board).is_ok());
        let mut shared = board.clone();
        shared[1].hpd = shared[0].hpd;
        let refused = plugs(Bus::new(&card, &props.ips), &shared)
            .err()
            .map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::VbiosInvalid));
        shared[1].hpd = DETECTORS as u8;
        let refused = plugs(Bus::new(&card, &props.ips), &shared)
            .err()
            .map(|e| e.kind);
        assert_eq!(refused, Some(ErrorKind::InvalidArgument));
    }

    #[test]
    fn a_connector_is_plugged_where_its_detector_senses_the_line_up() {
        let plugged_on = |read: &str| {
            let card = card_as(read);
            let mut props = DeviceProps::new();
            parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
            (connectors_of(NAVI48_VBIOS).unwrap().iter())
                .map(|c| plugged(Bus::new(&card, &props.ips), c).unwrap())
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
        let lit: std::vec::Vec<(u8, u8)> = (0..PHYS as u8)
            .filter(|be| {
                let en = dumped(&std::format!("regDIG{be}_DIG_BE_EN_CNTL"));
                r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE.get(en) != 0
            })
            .map(|be| {
                let cntl = dumped(&std::format!("regDIG{be}_DIG_BE_CNTL"));
                (be, r::DIG0_DIG_BE_CNTL_DIG_HPD_SELECT.get(cntl) as u8)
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
        let route = lit_route(Bus::new(card, &ips()))?;
        lit_display(Bus::new(card, &ips()), route, MOCK_MC_BASE, VRAM)
    }

    fn route_on(card: &MockPlatform) -> Route {
        lit_route(Bus::new(card, &ips())).expect("a lit route")
    }

    fn retime(card: &MockPlatform, mode: &Mode) -> Result<(), Error> {
        let ips = ips();
        let route = route_on(card);
        validate_timing(route, mode)?;
        block(card, blank_picture(Bus::new(card, &ips), route))?;
        block(card, stop_stream(Bus::new(card, &ips), route))?;
        block(card, stop_timing(Bus::new(card, &ips), route))?;
        block(card, start_timing(Bus::new(card, &ips), route, mode))?;
        block(card, start_stream(Bus::new(card, &ips), route, mode, 2700))?;
        show_picture(Bus::new(card, &ips), route, plane(FORMATS[0].1))
    }

    fn plane(pixels: Pixels) -> Plane {
        Plane {
            mc_addr: MOCK_MC_BASE,
            pitch_bytes: SHOWN.pitch_bytes,
            pixels,
        }
    }

    const SHOWN: Surface = Surface {
        vram_offset: 0,
        pitch_bytes: 1920 * 4,
        width: 1920,
        height: 1080,
    };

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
        let be_clk = r::DIG0_DIG_BE_CLK_CNTL.nth(2).unwrap();
        let be_cntl = r::DIG0_DIG_BE_CNTL.nth(2).unwrap();
        let config = r::HUBP0_DCSURF_SURFACE_CONFIG;
        let viewport = r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION;
        struct FieldBreak {
            what: &'static str,
            reg: Reg,
            field: RegField,
            value: u32,
        }
        let fb = |what, reg, field, value| FieldBreak {
            what,
            reg,
            field,
            value,
        };
        let fields = [
            fb(
                "the back end's clock off",
                be_clk,
                r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN,
                0,
            ),
            fb(
                "the back end sending dvi",
                be_clk,
                r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE,
                2,
            ),
            fb(
                "the back end disabled",
                r::DIG0_DIG_BE_EN_CNTL.nth(2).unwrap(),
                r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE,
                0,
            ),
            fb(
                "no sink sensed",
                r::HPD0_DC_HPD_INT_STATUS.nth(2).unwrap(),
                r::HPD0_DC_HPD_INT_STATUS_DC_HPD_SENSE,
                0,
            ),
            fb(
                "no front end feeding the back end",
                be_cntl,
                r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT,
                0,
            ),
            fb(
                "two front ends feeding the back end",
                be_cntl,
                r::DIG0_DIG_BE_CNTL_DIG_FE_SOURCE_SELECT,
                0b110,
            ),
            fb(
                "the front end disabled",
                r::DIG0_DIG_FE_EN_CNTL.nth(2).unwrap(),
                r::DIG0_DIG_FE_EN_CNTL_DIG_FE_ENABLE,
                0,
            ),
            fb(
                "the link not trained",
                r::DP0_DP_LINK_CNTL.nth(2).unwrap(),
                r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE,
                0,
            ),
            fb(
                "the video stream off",
                r::DP0_DP_VID_STREAM_CNTL.nth(2).unwrap(),
                r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_ENABLE,
                0,
            ),
            fb(
                "the timing generator off",
                r::OTG0_OTG_CONTROL,
                r::OTG0_OTG_CONTROL_OTG_MASTER_EN,
                0,
            ),
            fb(
                "an interlaced timing",
                r::OTG0_OTG_INTERLACE_CONTROL,
                r::OTG0_OTG_INTERLACE_CONTROL_OTG_INTERLACE_ENABLE,
                1,
            ),
            fb(
                "a sync pulse that starts after the counter does",
                r::OTG0_OTG_H_SYNC_A,
                r::OTG0_OTG_H_SYNC_A_OTG_H_SYNC_A_START,
                1,
            ),
            fb(
                "a sync pulse that outlasts the blanking",
                r::OTG0_OTG_V_SYNC_A,
                r::OTG0_OTG_V_SYNC_A_OTG_V_SYNC_A_END,
                42,
            ),
            fb(
                "blanking that ends where it starts",
                r::OTG0_OTG_H_BLANK_START_END,
                r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_END,
                2112,
            ),
            fb(
                "blanking that ends after it starts",
                r::OTG0_OTG_V_BLANK_START_END,
                r::OTG0_OTG_V_BLANK_START_END_OTG_V_BLANK_END,
                1122,
            ),
            fb(
                "blanking that starts past the total",
                r::OTG0_OTG_H_BLANK_START_END,
                r::OTG0_OTG_H_BLANK_START_END_OTG_H_BLANK_START,
                2201,
            ),
            fb(
                "the dp dto off",
                r::OTG0_PIXEL_RATE_CNTL,
                r::OTG0_PIXEL_RATE_CNTL_DP_DTO0_ENABLE,
                0,
            ),
            fb(
                "a pixel clock past 32 bits",
                r::OTG_PIXEL_RATE_DIV,
                r::OTG_PIXEL_RATE_DIV_DPDTO0_INT,
                15,
            ),
            fb(
                "a horizontal counter that steps by no known count",
                r::OTG0_OTG_H_TIMING_CNTL,
                r::OTG0_OTG_H_TIMING_CNTL_OTG_H_TIMING_DIV_MODE_CURR,
                2,
            ),
            fb(
                "two segments into the timing generator",
                r::ODM0_OPTC_DATA_SOURCE_SELECT,
                r::ODM0_OPTC_DATA_SOURCE_SELECT_OPTC_NUM_OF_INPUT_SEGMENT,
                1,
            ),
            fb(
                "no blender on the processor's output",
                r::MPC_OUT0_MUX,
                r::MPC_OUT0_MUX_MPC_OUT_MUX,
                0xf,
            ),
            fb(
                "a blender that is another processor's",
                r::MPCC0_MPCC_OPP_ID,
                r::MPCC0_MPCC_OPP_ID_MPCC_OPP_ID,
                1,
            ),
            fb(
                "a layer under the blender's",
                r::MPCC0_MPCC_BOT_SEL,
                r::MPCC0_MPCC_BOT_SEL_MPCC_BOT_SEL,
                1,
            ),
            fb(
                "a blender with no pipe",
                r::MPCC0_MPCC_TOP_SEL,
                r::MPCC0_MPCC_TOP_SEL_MPCC_TOP_SEL,
                0xf,
            ),
            fb(
                "the pipe blanked",
                r::HUBP0_DCHUBP_CNTL,
                r::HUBP0_DCHUBP_CNTL_HUBP_BLANK_EN,
                1,
            ),
            fb(
                "sixteen bits a channel",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_SURFACE_PIXEL_FORMAT,
                24,
            ),
            fb(
                "blue from red's channel",
                r::HUBPRET0_HUBPRET_CONTROL,
                r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CB_B,
                3,
            ),
            fb(
                "red from blue's channel",
                r::HUBPRET0_HUBPRET_CONTROL,
                r::HUBPRET0_HUBPRET_CONTROL_CROSSBAR_SRC_CR_R,
                2,
            ),
            fb(
                "a surface turned",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_ROTATION_ANGLE,
                1,
            ),
            fb(
                "a surface mirrored",
                config,
                r::HUBP0_DCSURF_SURFACE_CONFIG_H_MIRROR_EN,
                1,
            ),
            fb(
                "a viewport no pixels wide",
                viewport,
                r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_WIDTH,
                0,
            ),
            fb(
                "a viewport no rows high",
                viewport,
                r::HUBP0_DCSURF_PRI_VIEWPORT_DIMENSION_PRI_VIEWPORT_HEIGHT,
                0,
            ),
            fb(
                "rows closer than they are wide",
                r::HUBPREQ0_DCSURF_SURFACE_PITCH,
                r::HUBPREQ0_DCSURF_SURFACE_PITCH_PITCH,
                798,
            ),
            fb(
                "a surface below the aperture",
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH,
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS_HIGH_PRIMARY_SURFACE_ADDRESS_HIGH,
                0x7f,
            ),
        ];
        for b in fields {
            let card = card_as(DMU_LIT);
            card.display_reg(b.reg, |word| b.field.set(word, b.value));
            assert_eq!(lit_on(&card), Display::default(), "{}", b.what);
        }

        struct WordBreak {
            what: &'static str,
            reg: Reg,
            word: u32,
        }
        let wb = |what, reg, word| WordBreak { what, reg, word };
        let last_row = (VRAM - LIT.surface.bytes() + u64::from(LIT.surface.pitch_bytes)) as u32;
        let words = [
            wb(
                "a viewport that starts into the surface",
                r::HUBP0_DCSURF_PRI_VIEWPORT_START,
                1,
            ),
            wb("a dp dto with no modulo", r::DP_DTO0_MODULO, 0),
            wb("a dp dto with no rate", r::DP_DTO0_PHASE, 0),
            wb(
                "a surface whose last row is past the end of vram",
                r::HUBPREQ0_DCSURF_PRIMARY_SURFACE_ADDRESS,
                last_row,
            ),
        ];
        for b in words {
            let card = card_as(DMU_LIT);
            card.display_reg(b.reg, |_| b.word);
            assert_eq!(lit_on(&card), Display::default(), "{}", b.what);
        }
    }

    #[test]
    fn the_readout_follows_what_else_the_chain_may_hold() {
        let card = card_as(DMU_LIT);
        let pol = r::OTG0_OTG_H_SYNC_A_CNTL_OTG_H_SYNC_A_POL;
        card.display_reg(r::OTG0_OTG_H_SYNC_A_CNTL, |word| pol.set(word, 1));
        let lit = lit_on(&card);
        assert_eq!((lit.hsync_low, lit.vsync_low), (true, false));

        let card = card_as(DMU_LIT);
        let pol = r::OTG0_OTG_V_SYNC_A_CNTL_OTG_V_SYNC_A_POL;
        card.display_reg(r::OTG0_OTG_V_SYNC_A_CNTL, |word| pol.set(word, 1));
        let lit = lit_on(&card);
        assert_eq!((lit.hsync_low, lit.vsync_low), (false, true));

        let card = card_as(DMU_LIT);
        let whole = r::OTG_PIXEL_RATE_DIV_DPDTO0_INT;
        card.display_reg(r::OTG_PIXEL_RATE_DIV, |word| whole.set(word, 1));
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
            rreg32(card, props.ips.reg_at(reg).expect("a display register"))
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
        guard_bus(Bus::new(&lit, &props.ips));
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
        let word = r::OTG0_OTG_STATUS_POSITION_OTG_VERT_COUNT.set(0, line);
        r::OTG0_OTG_STATUS_POSITION_OTG_HORZ_COUNT.set(word, steps)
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
        card.display_reg(r::OTG0_OTG_H_TIMING_CNTL, |word| div.set(word, 0));
        let (_, scan) = scan_on(&card).expect("lit");
        let place = scan.position(&told(&[counts(41, 192 + 7)]));
        assert_eq!((place.line, place.pixel), (0, 7));
        card.display_reg(r::OTG0_OTG_H_TIMING_CNTL, |word| div.set(word, 1));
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
        assert_eq!(r::OTG0_OTG_CONTROL.index(3), Some(3));
        assert_eq!(r::OTG0_OTG_CONTROL.index(4), None);
        assert_eq!(r::HPD0_DC_HPD_INT_STATUS.index(7), None);
    }
    const XFA240_144: Mode = Mode {
        timing: Timing {
            pixel_clock_hz: 325_080_000,
            h: Axis {
                total: 2056,
                active: 1920,
                front_porch: 24,
                sync: 32,
            },
            v: Axis {
                total: 1098,
                active: 1080,
                front_porch: 3,
                sync: 5,
            },
        },
        hsync_low: false,
        vsync_low: false,
    };

    fn ips() -> IpTable {
        let mut props = DeviceProps::new();
        parse_discovery_binary(NAVI48_DISCOVERY, &mut props).expect("navi 48's table parses");
        props.ips
    }

    fn scheduled() -> MockPlatform {
        let card = card_as(DMU_LIT);
        for (reg, word) in [
            (r::HUBPREQ0_REF_FREQ_TO_PIX_FREQ, 176_527),
            (r::HUBPREQ0_BLANK_OFFSET_0, 41 << 16 | 64),
            (r::HUBPREQ0_BLANK_OFFSET_1, 4488),
            (r::HUBPREQ0_DST_DIMENSIONS, 189_629),
            (r::HUBPREQ0_DST_AFTER_SCALER, 73),
            (r::HUBPREQ0_PER_LINE_DELIVERY, 646),
            (r::HUBPREQ0_PER_LINE_DELIVERY_PRE, 646),
            (r::HUBPREQ0_DCN_SURF0_TTU_CNTL0, 8 << 24 | 22_065),
            (r::HUBPREQ0_DCN_SURF0_TTU_CNTL1, 22_065),
            (r::HUBPREQ0_DCN_TTU_QOS_WM, 2962 << 16),
        ] {
            card.display_reg(reg, |_| word);
        }
        card
    }

    fn reg_on(card: &MockPlatform, reg: Reg) -> u32 {
        rreg32(card, ips().reg_at(reg).expect("a display register"))
    }

    #[test]
    fn a_retimed_display_reads_back_as_the_mode_it_was_given() {
        let card = scheduled();
        retime(&card, &XFA240_144).expect("retimed");
        let lit = lit_on(&card);
        assert_eq!(lit.timing, XFA240_144.timing);
        assert_eq!((lit.hsync_low, lit.vsync_low), (false, false));
        assert_eq!((lit.surface, lit.pipe), (SHOWN, LIT.pipe));

        card.delay_us(7_000);
        let dp = |reg| reg_on(&card, Reg::nth(reg, 2).unwrap());
        let stream = dp(r::DP0_DP_VID_STREAM_CNTL);
        assert_eq!(
            r::DP0_DP_VID_STREAM_CNTL_DP_VID_STREAM_STATUS.get(stream),
            1
        );
        assert_eq!(dp(r::DP0_DP_MSA_TIMING_PARAM1), 2056 << 16 | 1098);
        assert_eq!(dp(r::DP0_DP_MSA_TIMING_PARAM2), (32 + 80) << 16 | (5 + 10));
        assert_eq!(dp(r::DP0_DP_MSA_TIMING_PARAM3), 32 << 16 | 5);
        assert_eq!(dp(r::DP0_DP_MSA_TIMING_PARAM4), 1920 << 16 | 1080);
        let fifo = reg_on(&card, r::DIG0_DIG_FIFO_CTRL0.nth(2).unwrap());
        assert_eq!(r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_ENABLE.get(fifo), 1);
        assert_eq!(r::DIG0_DIG_FIFO_CTRL0_DIG_FIFO_RESET.get(fifo), 0);
    }

    #[test]
    fn a_retimed_display_scans_at_its_new_rate() {
        let card = scheduled();
        retime(&card, &XFA240_144).expect("retimed");
        let (_, scan) = scan_on(&card).expect("lit");
        let io = PlatformIrqIo(&card);
        let before = scan.blanks(&io);
        card.delay_us(1_000_000);
        let frames = (scan.blanks(&io) + Scan::BLANKS - before) % Scan::BLANKS;
        assert!((143..=145).contains(&frames), "{frames} frames in a second");
    }

    #[test]
    fn a_mode_refused_leaves_the_display_as_it_was() {
        let no_porch = |mut mode: Mode| {
            mode.timing.v.front_porch = 0;
            mode
        };
        let short_blank = |mut mode: Mode| {
            mode.timing.h.total = mode.timing.h.active + MIN_H_BLANK - 1;
            mode
        };
        let sync_past_blank = |mut mode: Mode| {
            mode.timing.v.sync = mode.timing.v.total - mode.timing.v.active;
            mode
        };
        for mode in [
            no_porch(XFA240_144),
            short_blank(XFA240_144),
            sync_past_blank(XFA240_144),
        ] {
            let card = card_as(DMU_LIT);
            assert!(retime(&card, &mode).is_err());
            assert_eq!(lit_on(&card), LIT);
        }
        let card = card_as(DMU_LIT);
        let mut short = XFA240_144;
        short.timing.v.total = short.timing.v.active + 13;
        assert!(retime(&card, &short).is_err());
        assert_eq!(lit_on(&card), LIT);
    }

    fn mode_of(pixel_clock_hz: u32, h: [u16; 4], v: [u16; 4]) -> Mode {
        let axis = |[active, front_porch, sync, total]: [u16; 4]| Axis {
            total,
            active,
            front_porch,
            sync,
        };
        Mode {
            timing: Timing {
                pixel_clock_hz,
                h: axis(h),
                v: axis(v),
            },
            hsync_low: false,
            vsync_low: false,
        }
    }

    #[test]
    fn a_schedule_is_amdgpus_at_the_modes_it_lit() {
        // Read off a navi 48 that amdgpu lit from a reset.
        let read = [
            (
                mode_of(148_500_000, [1920, 88, 44, 2200], [1080, 4, 5, 1125]),
                [
                    0x0002_b18f,
                    0x0029_0040,
                    0x0000_1188,
                    0x0002_e4bd,
                    0x0000_0286,
                    0x0800_5631,
                    0x0b92_0000,
                    0x0000_002c,
                    0x006c_0226,
                    0x0000_0096,
                    0x0461_0002,
                    0x0000_001d,
                ],
            ),
            (
                mode_of(74_250_000, [1280, 110, 40, 1650], [720, 5, 5, 750]),
                [
                    0x0005_631f,
                    0x0019_00af,
                    0x0000_0ba8,
                    0x0004_571c,
                    0x0000_035d,
                    0x0800_ac63,
                    0x115c_0000,
                    0x0000_001d,
                    0x006c_019d,
                    0x0000_0096,
                    0x02e9_0003,
                    0x0000_0013,
                ],
            ),
            (
                mode_of(146_250_000, [1680, 104, 176, 2240], [1050, 3, 6, 1089]),
                [
                    0x0002_bc2b,
                    0x0024_009b,
                    0x0000_10fc,
                    0x0002_fdcf,
                    0x0000_024e,
                    0x0800_5785,
                    0x0bf7_0000,
                    0x0000_0026,
                    0x006c_0230,
                    0x0000_0096,
                    0x043e_0001,
                    0x0000_001c,
                ],
            ),
        ];
        let regs = [
            r::HUBPREQ0_REF_FREQ_TO_PIX_FREQ,
            r::HUBPREQ0_BLANK_OFFSET_0,
            r::HUBPREQ0_BLANK_OFFSET_1,
            r::HUBPREQ0_DST_DIMENSIONS,
            r::HUBPREQ0_PER_LINE_DELIVERY,
            r::HUBPREQ0_DCN_SURF0_TTU_CNTL0,
            r::HUBPREQ0_DCN_TTU_QOS_WM,
            r::OTG0_OTG_VSTARTUP_PARAM,
            r::OTG0_OTG_VUPDATE_PARAM,
            r::OTG0_OTG_VREADY_PARAM,
            r::VTG0_CONTROL,
            r::OTG0_OTG_PSTATE_REGISTER,
        ];
        for (mode, words) in read {
            let plan = timing_plan(Route::of(2), &mode).expect("a schedule");
            for (reg, amdgpu) in regs.into_iter().zip(words) {
                let &RegWrite { mask, word, .. } = (plan.as_slice().iter())
                    .find(|e| Some(e.reg) == reg.nth(0))
                    .expect("in the schedule");
                assert_eq!(
                    word,
                    amdgpu & mask,
                    "{reg:?} at {}",
                    mode.timing.pixel_clock_hz
                );
            }
        }
    }

    #[test]
    fn the_lit_pipe_holds_the_return_buffer_left_over() {
        let det = |card: &MockPlatform, i| {
            let word = reg_on(card, r::DCHUBBUB_DET0_CTRL.nth(i).unwrap());
            r::DCHUBBUB_DET0_CTRL_DET0_SIZE.get(word)
        };
        let card = card_as(DMU_LIT);
        card.display_reg(r::DCHUBBUB_COMPBUF_CTRL, |_| 0x0004_0101);
        card.display_reg(r::DCHUBBUB_DET0_CTRL, |_| 0x0303);
        widen_buffer(Bus::new(&card, &ips()), 0).unwrap();
        assert_eq!(det(&card, 0), 20);
        assert_eq!(
            reg_on(&card, r::DCHUBBUB_DET0_CTRL) >> 8,
            3,
            "its current size untouched"
        );

        card.display_reg(r::DCHUBBUB_DET0_CTRL, |_| 3);
        card.display_reg(r::DCHUBBUB_DET0_CTRL.nth(2).unwrap(), |_| 2);
        widen_buffer(Bus::new(&card, &ips()), 0).unwrap();
        assert_eq!(det(&card, 0), 18);
        card.display_reg(r::DCHUBBUB_DET0_CTRL.nth(2).unwrap(), |_| 19);
        widen_buffer(Bus::new(&card, &ips()), 0).unwrap();
        assert_eq!(det(&card, 0), 18);
    }

    #[test]
    fn a_pipe_that_scales_keeps_its_scaler() {
        let card = card_as(DMU_LIT);
        card.display_reg(r::DSCL0_SCL_VERT_FILTER_SCALE_RATIO, |_| RATIO_ONE / 2);
        block(&card, adopt(Bus::new(&card, &ips()), route_on(&card))).expect("adopted");
        let mode = reg_on(&card, r::DSCL0_SCL_MODE);
        assert_ne!(r::DSCL0_SCL_MODE_DSCL_MODE.get(mode), SCALING_BYPASS);
    }

    #[test]
    fn a_request_in_the_blank_turns_urgent_in_time_for_the_first_line() {
        let ttu = |card: &MockPlatform| {
            let word = reg_on(card, r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL);
            (
                r::HUBPREQ0_DCN_GLOBAL_TTU_CNTL_MIN_TTU_VBLANK.get(word),
                word >> 24,
            )
        };
        let card = card_as(DMU_LIT);
        assert_eq!(ttu(&card), (20_650, 0xe0));
        block(&card, adopt(Bus::new(&card, &ips()), route_on(&card))).expect("adopted");
        assert_eq!(ttu(&card), (9629 - URGENT_CYCLES, 0xe0));
        assert_eq!(lit_on(&card), LIT, "the display otherwise as it was");
    }

    #[test]
    fn a_stopped_stream_is_not_lit_and_lights_again_on_its_route() {
        let card = scheduled();
        let ips = ips();
        let route = route_on(&card);
        block(&card, blank_picture(Bus::new(&card, &ips), route)).expect("blanked");
        block(&card, stop_stream(Bus::new(&card, &ips), route)).expect("stopped");
        block(&card, stop_timing(Bus::new(&card, &ips), route)).expect("timing off");
        assert_eq!(lit_route(Bus::new(&card, &ips)), None);
        assert_eq!(
            lit_display(Bus::new(&card, &ips), route, MOCK_MC_BASE, VRAM),
            None
        );
        block(&card, stop_stream(Bus::new(&card, &ips), route)).expect("nothing to stop");
        block(
            &card,
            start_timing(Bus::new(&card, &ips), route, &XFA240_144),
        )
        .expect("timing on");
        block(
            &card,
            start_stream(Bus::new(&card, &ips), route, &XFA240_144, 2700),
        )
        .expect("stream on");
        show_picture(Bus::new(&card, &ips), route, plane(FORMATS[0].1)).expect("picture on");
        assert_eq!(lit_on(&card).timing, XFA240_144.timing);
        assert_eq!(card.take_refused(), None);
    }

    #[test]
    fn the_mock_refuses_cutting_a_live_stream_or_stopping_otg_early() {
        let card = scheduled();
        let ips = ips();
        let route = route_on(&card);
        block(&card, stop_stream(Bus::new(&card, &ips), route)).expect("stream stopped");
        assert_eq!(
            card.take_refused().as_deref(),
            Some("video stream stopped before a black frame scanned out")
        );

        let card = scheduled();
        let route = route_on(&card);
        block(&card, stop_timing(Bus::new(&card, &ips), route)).expect("timing stopped");
        assert_eq!(
            card.take_refused().as_deref(),
            Some("timing generator stopped under an active video stream")
        );
    }

    #[test]
    fn a_cursor_over_an_edge_hangs_off_it_by_its_hot_spot() {
        let area = [1920, 1080];
        assert_eq!(place(10, 20, area), Some(([10, 20], [0, 0])));
        assert_eq!(place(-10, -63, area), Some(([0, 0], [10, 63])));
        assert_eq!(place(1919, 1079, area), Some(([1919, 1079], [0, 0])));
        for (x, y) in [
            (-64, 0),
            (0, -64),
            (1920, 0),
            (0, 1080),
            (i32::MIN, i32::MAX),
        ] {
            assert_eq!(place(x, y, area), None, "a cursor at {x}, {y}");
        }
    }

    #[test]
    fn a_cursor_is_written_whole_under_its_lock_and_adopting_hides_it() {
        let card = card_as(DMU_LIT);
        let route = route_on(&card);
        card.display_reg(r::CURSOR0_0_CURSOR_CONTROL, |_| u32::MAX);
        card.display_reg(r::CNVC_CFG0_PRE_DEGAM, |_| 1);
        let mc_addr = MOCK_MC_BASE + 0x1_2345_6000;
        cursor(
            Bus::new(&card, &ips()),
            route,
            Some(CursorImage {
                mc_addr,
                at: [0, 7],
                hot: [5, 0],
            }),
        )
        .expect("drawn");
        assert_eq!(card.take_refused(), None);
        assert_eq!(
            reg_on(&card, r::CURSOR0_0_CURSOR_CONTROL),
            1 | 2 << 8 | 3 << 24,
            "on, premultiplied, rows of 64 fetched 8 at a time, and no more"
        );
        assert_eq!(
            [
                reg_on(&card, r::CURSOR0_0_CURSOR_SURFACE_ADDRESS),
                reg_on(&card, r::CURSOR0_0_CURSOR_SURFACE_ADDRESS_HIGH),
            ],
            split(mc_addr)
        );
        assert_eq!(reg_on(&card, r::CURSOR0_0_CURSOR_SIZE), 64 << 16 | 64);
        assert_eq!(reg_on(&card, r::CURSOR0_0_CURSOR_POSITION), 7);
        assert_eq!(reg_on(&card, r::CURSOR0_0_CURSOR_HOT_SPOT), 5 << 16);
        assert_eq!(
            reg_on(&card, r::CM_CUR0_CURSOR0_CONTROL),
            0x84 | 1 | 1 << 3 | 2 << 4,
            "out of srgb as the surface is"
        );
        assert_eq!(
            reg_on(&card, r::CUR_VUPDATE_LOCK_SET0),
            0,
            "the lock let go"
        );

        card.display_reg(r::CM0_CM_CONTROL, |_| 1);
        card.display_reg(r::CM0_CM_GAMCOR_CONTROL, |_| 1);
        block(&card, adopt(Bus::new(&card, &ips()), route)).expect("adopted");
        assert_eq!(card.take_refused(), None);
        assert_eq!(
            [
                r::CM0_CM_CONTROL,
                r::CM0_CM_GAMCOR_CONTROL,
                r::CM0_CM_HDR_MULT_COEF
            ]
            .map(|reg| reg_on(&card, reg)),
            [0, 0, 0x1_f000],
            "the color block, the cursor's blend in it, let in to pass color through"
        );
        assert_eq!(reg_on(&card, r::CURSOR0_0_CURSOR_CONTROL), 2 << 8 | 3 << 24);
        assert_eq!(
            reg_on(&card, r::CM_CUR0_CURSOR0_CONTROL),
            0x84 | 1 << 3 | 2 << 4
        );

        let at = ips().reg_at(r::CURSOR0_0_CURSOR_POSITION);
        wreg32(&card, at.expect("a display register"), 0);
        assert_eq!(
            card.take_refused().as_deref(),
            Some("the cursor written outside its lock")
        );
    }

    #[test]
    fn a_memory_clock_switch_is_kept_out_of_the_lines_it_lasts() {
        let card = scheduled();
        let kept = |card: &MockPlatform| {
            r::OTG0_OTG_PSTATE_REGISTER_OTG_PSTATE_KEEPOUT_START
                .get(reg_on(card, r::OTG0_OTG_PSTATE_REGISTER))
        };
        assert_eq!(kept(&card), 0);
        block(&card, adopt(Bus::new(&card, &ips()), route_on(&card))).expect("adopted");
        assert_eq!(kept(&card), 29);
    }
}
