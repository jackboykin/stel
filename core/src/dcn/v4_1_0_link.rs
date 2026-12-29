//! No register path programs the phy on this block, so every phy change is a
//! `DIG1_TRANSMITTER_CONTROL` command to the display microcontroller
//! (`command_table2.c`). This card's vbios has no table for it, so the v1.7
//! layout goes over the mailbox, as linux's fallback does.

use super::super::bus::Bus;
use super::super::dp::aux::Channel;
use super::super::dp::caps::{Caps, Link};
use super::super::dp::train::{self, Drive, Pattern, Source};
use super::super::error::{Error, ErrorKind};
use super::super::platform::Platform;
use super::super::props::{Connector, ConnectorKind};
use super::super::vbios_defs::CONNECTOR_OBJECT_ID_DISPLAYPORT;
use super::micro_defs::{
    ATOM_ENCODER_MODE_DP, ATOM_TRANSMITTER_ACTION_DISABLE, ATOM_TRANSMITTER_ACTION_ENABLE,
    ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH, CMD_HEADER_PAYLOAD_BYTES, CMD_HEADER_SIZE,
    CMD_HEADER_SUB_TYPE, CMD_HEADER_TYPE, DMUB_CMD__VBIOS,
    DMUB_CMD__VBIOS_DIG1_TRANSMITTER_CONTROL, DMUB_RB_CMD_SIZE, TX_CONTROL_ACTION,
    TX_CONTROL_CONNOBJ_ID, TX_CONTROL_DIGFE_SEL, TX_CONTROL_DIGMODE, TX_CONTROL_DPLANESET,
    TX_CONTROL_HPDSEL, TX_CONTROL_LANENUM, TX_CONTROL_PHYID, TX_CONTROL_SIZE,
    TX_CONTROL_SYMCLK_10KHZ,
};
use super::v4_1_0::{DIG_MODE_DP, backend_on, detector};
use super::v4_1_0_micro::{Command, Micro};
use super::v4_1_0_regs as r;

const IDLE_BS_INTERVAL: u32 = 0x2000;
const SCRAMBLER_BS_COUNT: u32 = 0x1ff;

fn check_connector(connector: &Connector) -> Result<(u8, u8), Error> {
    if connector.kind != ConnectorKind::DisplayPort {
        return Err(ErrorKind::Unsupported.at(
            "a displayport connector",
            connector.phy,
            connector.hpd,
        ));
    }
    let phy = (r::DIG0_DIG_BE_CNTL.index(connector.phy.into())).ok_or(
        ErrorKind::InvalidArgument.at("connector's phy on the display block", connector.phy, 0u8),
    )?;
    let hpd = detector(connector)?;
    Ok((phy, hpd))
}

fn symclk_10khz(link: Link) -> Result<u32, Error> {
    link.code_8b10b()?;
    Ok(link.lane_mbps.wrapping_mul(10))
}

fn transmitter_command(
    phy: u8,
    hpd: u8,
    action: u8,
    mode_or_drive: u8,
    lanes: u8,
    symclk_10khz: u32,
    connobj_id: u8,
) -> Command {
    let header = CMD_HEADER_TYPE.set(0, DMUB_CMD__VBIOS);
    let header = CMD_HEADER_SUB_TYPE.set(header, DMUB_CMD__VBIOS_DIG1_TRANSMITTER_CONTROL);
    let header = CMD_HEADER_PAYLOAD_BYTES.set(header, TX_CONTROL_SIZE as u32);
    let mut command = [0; DMUB_RB_CMD_SIZE as usize];
    command[..CMD_HEADER_SIZE].copy_from_slice(&header.to_le_bytes());
    let body = &mut command[CMD_HEADER_SIZE..];
    body[TX_CONTROL_PHYID] = phy;
    body[TX_CONTROL_ACTION] = action;
    body[TX_CONTROL_DIGMODE] = mode_or_drive;
    body[TX_CONTROL_LANENUM] = lanes;
    body[TX_CONTROL_SYMCLK_10KHZ..TX_CONTROL_SYMCLK_10KHZ + 4]
        .copy_from_slice(&symclk_10khz.to_le_bytes());
    // Atom numbers HPD lines from 1 (`ATOM_TRANSMITTER_V6_HPD1_SEL`), 0 unassigned.
    body[TX_CONTROL_HPDSEL] = hpd.wrapping_add(1);
    body[TX_CONTROL_DIGFE_SEL] = 0;
    body[TX_CONTROL_CONNOBJ_ID] = connobj_id;
    command
}

fn setup_backend<P: Platform>(be: Bus<'_, P>) -> Result<(), Error> {
    be.update(&[
        (r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE, DIG_MODE_DP),
        (r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN, 1),
        (r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE, 1),
    ])
}

pub(crate) fn lanes<P: Platform>(
    bus: Bus<'_, P>,
    connector: &Connector,
) -> Result<Option<u8>, Error> {
    let be = bus.nth(check_connector(connector)?.0);
    if !backend_on(be)? {
        return Ok(None);
    }
    let udi = be.get(r::DP0_DP_CONFIG_DP_UDI_LANES)? as u8;
    Ok(Some(udi.wrapping_add(1)))
}

pub(crate) fn training_complete<P: Platform>(
    bus: Bus<'_, P>,
    connector: &Connector,
) -> Result<bool, Error> {
    let be = bus.nth(check_connector(connector)?.0);
    be.on(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE)
}

pub(crate) async fn enable<P: Platform>(
    bus: Bus<'_, P>,
    micro: &mut Micro,
    connector: &Connector,
    link: Link,
) -> Result<(), Error> {
    let (phy, hpd) = check_connector(connector)?;
    let symclk = symclk_10khz(link)?;
    let be = bus.nth(phy);
    setup_backend(be)?;
    be.set(&[(
        r::DP0_DP_CONFIG_DP_UDI_LANES,
        link.lanes.saturating_sub(1).into(),
    )])?;
    be.update(&[(r::DP0_DP_DPHY_SCRAM_CNTL_DPHY_SCRAMBLER_ADVANCE, 1)])?;
    let command = transmitter_command(
        phy,
        hpd,
        ATOM_TRANSMITTER_ACTION_ENABLE,
        ATOM_ENCODER_MODE_DP,
        link.lanes,
        symclk,
        0,
    );
    micro.send(bus, &command).await
}

pub(crate) async fn disable<P: Platform>(
    bus: Bus<'_, P>,
    micro: &mut Micro,
    connector: &Connector,
) -> Result<(), Error> {
    let (phy, hpd) = check_connector(connector)?;
    let be = bus.nth(phy);
    if !backend_on(be)? {
        return Ok(());
    }
    let command = transmitter_command(
        phy,
        hpd,
        ATOM_TRANSMITTER_ACTION_DISABLE,
        ATOM_ENCODER_MODE_DP,
        0,
        0,
        CONNECTOR_OBJECT_ID_DISPLAYPORT as u8,
    );
    micro.send(bus, &command).await?;
    be.write(r::DP0_DP_DPHY_TRAINING_PATTERN_SEL, 0)?;
    be.update(&[(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE, 0)])?;
    be.write(r::DP0_DP_DPHY_INTERNAL_CTRL, 0)
}

pub(crate) async fn train<P: Platform, C: Channel>(
    bus: Bus<'_, P>,
    micro: &mut Micro,
    connector: &Connector,
    aux: &mut C,
    caps: &Caps,
    link: Link,
) -> Result<Drive, Error> {
    let (phy, hpd) = check_connector(connector)?;
    let symclk_10khz = symclk_10khz(link)?;
    let mut source = PhySource {
        be: bus.nth(phy),
        micro,
        hpd,
        lanes: link.lanes,
        symclk_10khz,
    };
    train::train(aux, &mut source, caps, link).await
}

struct PhySource<'a, P> {
    be: Bus<'a, P>,
    micro: &'a mut Micro,
    hpd: u8,
    lanes: u8,
    symclk_10khz: u32,
}

impl<P: Platform> Source for PhySource<'_, P> {
    fn send(&mut self, pattern: Option<Pattern>) -> Result<(), Error> {
        let be = self.be;
        let complete = r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE;
        if let Some(pattern) = pattern {
            let sel = match pattern {
                Pattern::One => 0,
                Pattern::Two => 1,
                Pattern::Three => 2,
                Pattern::Four => 3,
            };
            be.set(&[(
                r::DP0_DP_DPHY_TRAINING_PATTERN_SEL_DPHY_TRAINING_PATTERN_SEL,
                sel,
            )])?;
            be.update(&[(complete, 0)])?;
        } else {
            be.write(r::DP0_DP_DPHY_INTERNAL_CTRL, 0)?;
            be.update(&[
                (
                    r::DP0_DP_LINK_FRAMING_CNTL_DP_IDLE_BS_INTERVAL,
                    IDLE_BS_INTERVAL,
                ),
                (r::DP0_DP_LINK_FRAMING_CNTL_DP_VBID_DISABLE, 0),
                (r::DP0_DP_LINK_FRAMING_CNTL_DP_VID_ENHANCED_FRAME_MODE, 1),
                (
                    r::DP0_DP_DPHY_SCRAM_CNTL_DPHY_SCRAMBLER_BS_COUNT,
                    SCRAMBLER_BS_COUNT,
                ),
                (complete, 1),
            ])?;
        }
        be.update(&[
            (r::DP0_DP_DPHY_CNTL_DPHY_BYPASS, 0),
            (r::DP0_DP_DPHY_PRBS_CNTL_DPHY_PRBS_EN, 0),
        ])?;
        // Firmware enable can disturb the back end's mode (`link_dpms.c`).
        if pattern.is_none() {
            setup_backend(be)?;
        }
        Ok(())
    }

    async fn drive(&mut self, drive: Drive) -> Result<(), Error> {
        let dplaneset = (drive.swing & 3) | ((drive.emphasis & 3) << 3);
        const _: () = assert!(TX_CONTROL_DPLANESET == TX_CONTROL_DIGMODE);
        let command = transmitter_command(
            self.be.nth,
            self.hpd,
            ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH,
            dplaneset,
            self.lanes,
            self.symclk_10khz,
            CONNECTOR_OBJECT_ID_DISPLAYPORT as u8,
        );
        for _ in 0..self.lanes {
            self.micro.send(self.be.nth(0), &command).await?;
        }
        Ok(())
    }
}
