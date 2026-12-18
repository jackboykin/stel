//! No register path programs the phy on this block, so every phy change is a
//! `DIG1_TRANSMITTER_CONTROL` command to the display microcontroller
//! (`command_table2.c`). This card's vbios has no table for it, so the v1.7
//! layout goes over the mailbox, as linux's fallback does.

use super::super::dp::aux::Channel;
use super::super::dp::caps::{Caps, Link};
use super::super::dp::train::{self, Drive, Pattern, Source};
use super::super::error::{Error, ErrorKind};
use super::super::platform::{Platform, field_get, field_set};
use super::super::props::{Connector, ConnectorKind, IpTable};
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
use super::v4_1_0::{Block, DIG, DIG_MODE_DP, DP, HPD, backend_on};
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
    let phy = DIG
        .index(connector.phy.into())
        .ok_or(ErrorKind::InvalidArgument.at(
            "connector's phy on the display block",
            connector.phy,
            0u8,
        ))?;
    let hpd = HPD
        .index(connector.hpd.into())
        .ok_or(ErrorKind::InvalidArgument.at(
            "connector's hot plug detector",
            connector.phy,
            connector.hpd,
        ))?;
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
    let header = field_set(0, CMD_HEADER_TYPE, DMUB_CMD__VBIOS);
    let header = field_set(
        header,
        CMD_HEADER_SUB_TYPE,
        DMUB_CMD__VBIOS_DIG1_TRANSMITTER_CONTROL,
    );
    let header = field_set(header, CMD_HEADER_PAYLOAD_BYTES, TX_CONTROL_SIZE as u32);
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

fn setup_backend<P: Platform>(block: &Block<'_, P>, phy: u8) -> Result<(), Error> {
    block.update(
        DIG.nth(r::DIG0_DIG_BE_CLK_CNTL, phy),
        &[
            (r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_MODE, DIG_MODE_DP),
            (r::DIG0_DIG_BE_CLK_CNTL_DIG_BE_CLK_EN, 1),
        ],
    )?;
    block.update(
        DIG.nth(r::DIG0_DIG_BE_EN_CNTL, phy),
        &[(r::DIG0_DIG_BE_EN_CNTL_DIG_BE_ENABLE, 1)],
    )
}

pub(crate) fn lanes<P: Platform>(
    p: &P,
    ips: &IpTable,
    connector: &Connector,
) -> Result<Option<u8>, Error> {
    let (phy, _) = check_connector(connector)?;
    let block = Block { p, ips };
    if !backend_on(&block, phy)? {
        return Ok(None);
    }
    let cfg = block.read(DP.nth(r::DP0_DP_CONFIG, phy))?;
    let udi = field_get(cfg, r::DP0_DP_CONFIG_DP_UDI_LANES) as u8;
    Ok(Some(udi.wrapping_add(1)))
}

pub(crate) fn training_complete<P: Platform>(
    p: &P,
    ips: &IpTable,
    connector: &Connector,
) -> Result<bool, Error> {
    let (phy, _) = check_connector(connector)?;
    let cntl = Block { p, ips }.read(DP.nth(r::DP0_DP_LINK_CNTL, phy))?;
    Ok(field_get(cntl, r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE) != 0)
}

fn clear_training<P: Platform>(p: &P, ips: &IpTable, connector: &Connector) -> Result<(), Error> {
    let (phy, _) = check_connector(connector)?;
    let block = Block { p, ips };
    block.write(DP.nth(r::DP0_DP_DPHY_TRAINING_PATTERN_SEL, phy), 0)?;
    block.update(
        DP.nth(r::DP0_DP_LINK_CNTL, phy),
        &[(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE, 0)],
    )?;
    block.write(DP.nth(r::DP0_DP_DPHY_INTERNAL_CTRL, phy), 0)
}

pub(crate) async fn enable<P: Platform>(
    p: &P,
    ips: &IpTable,
    micro: &mut Micro,
    connector: &Connector,
    link: Link,
) -> Result<(), Error> {
    let (phy, hpd) = check_connector(connector)?;
    let symclk = symclk_10khz(link)?;
    let block = Block { p, ips };
    setup_backend(&block, phy)?;
    block.write(
        DP.nth(r::DP0_DP_CONFIG, phy),
        field_set(
            0,
            r::DP0_DP_CONFIG_DP_UDI_LANES,
            u32::from(link.lanes.saturating_sub(1)),
        ),
    )?;
    block.update(
        DP.nth(r::DP0_DP_DPHY_SCRAM_CNTL, phy),
        &[(r::DP0_DP_DPHY_SCRAM_CNTL_DPHY_SCRAMBLER_ADVANCE, 1)],
    )?;
    let command = transmitter_command(
        phy,
        hpd,
        ATOM_TRANSMITTER_ACTION_ENABLE,
        ATOM_ENCODER_MODE_DP,
        link.lanes,
        symclk,
        0,
    );
    micro.send(p, ips, &command).await
}

pub(crate) async fn disable<P: Platform>(
    p: &P,
    ips: &IpTable,
    micro: &mut Micro,
    connector: &Connector,
) -> Result<(), Error> {
    let (phy, hpd) = check_connector(connector)?;
    if !backend_on(&Block { p, ips }, phy)? {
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
    micro.send(p, ips, &command).await?;
    clear_training(p, ips, connector)
}

pub(crate) async fn train<P: Platform, C: Channel>(
    p: &P,
    ips: &IpTable,
    micro: &mut Micro,
    connector: &Connector,
    aux: &mut C,
    caps: &Caps,
    link: Link,
) -> Result<Drive, Error> {
    let (phy, hpd) = check_connector(connector)?;
    let symclk_10khz = symclk_10khz(link)?;
    let mut source = PhySource {
        p,
        ips,
        micro,
        phy,
        hpd,
        lanes: link.lanes,
        symclk_10khz,
    };
    train::train(aux, &mut source, caps, link).await
}

struct PhySource<'a, P> {
    p: &'a P,
    ips: &'a IpTable,
    micro: &'a mut Micro,
    phy: u8,
    hpd: u8,
    lanes: u8,
    symclk_10khz: u32,
}

impl<P: Platform> Source for PhySource<'_, P> {
    fn send(&mut self, pattern: Option<Pattern>) -> Result<(), Error> {
        let block = Block {
            p: self.p,
            ips: self.ips,
        };
        let dp = |reg| DP.nth(reg, self.phy);
        match pattern {
            Some(pattern) => {
                let sel = match pattern {
                    Pattern::One => 0,
                    Pattern::Two => 1,
                    Pattern::Three => 2,
                    Pattern::Four => 3,
                };
                block.write(
                    dp(r::DP0_DP_DPHY_TRAINING_PATTERN_SEL),
                    field_set(
                        0,
                        r::DP0_DP_DPHY_TRAINING_PATTERN_SEL_DPHY_TRAINING_PATTERN_SEL,
                        sel,
                    ),
                )?;
                block.update(
                    dp(r::DP0_DP_LINK_CNTL),
                    &[(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE, 0)],
                )?;
            }
            None => {
                block.write(dp(r::DP0_DP_DPHY_INTERNAL_CTRL), 0)?;
                block.update(
                    dp(r::DP0_DP_LINK_FRAMING_CNTL),
                    &[
                        (
                            r::DP0_DP_LINK_FRAMING_CNTL_DP_IDLE_BS_INTERVAL,
                            IDLE_BS_INTERVAL,
                        ),
                        (r::DP0_DP_LINK_FRAMING_CNTL_DP_VBID_DISABLE, 0),
                        (r::DP0_DP_LINK_FRAMING_CNTL_DP_VID_ENHANCED_FRAME_MODE, 1),
                    ],
                )?;
                block.update(
                    dp(r::DP0_DP_DPHY_SCRAM_CNTL),
                    &[(
                        r::DP0_DP_DPHY_SCRAM_CNTL_DPHY_SCRAMBLER_BS_COUNT,
                        SCRAMBLER_BS_COUNT,
                    )],
                )?;
                block.update(
                    dp(r::DP0_DP_LINK_CNTL),
                    &[(r::DP0_DP_LINK_CNTL_DP_LINK_TRAINING_COMPLETE, 1)],
                )?;
            }
        }
        block.update(
            dp(r::DP0_DP_DPHY_CNTL),
            &[(r::DP0_DP_DPHY_CNTL_DPHY_BYPASS, 0)],
        )?;
        block.update(
            dp(r::DP0_DP_DPHY_PRBS_CNTL),
            &[(r::DP0_DP_DPHY_PRBS_CNTL_DPHY_PRBS_EN, 0)],
        )?;
        // Firmware enable can disturb the back end's mode (`link_dpms.c`).
        if pattern.is_none() {
            setup_backend(&block, self.phy)?;
        }
        Ok(())
    }

    async fn drive(&mut self, drive: Drive) -> Result<(), Error> {
        let dplaneset = (drive.swing & 3) | ((drive.emphasis & 3) << 3);
        const _: () = assert!(TX_CONTROL_DPLANESET == TX_CONTROL_DIGMODE);
        let command = transmitter_command(
            self.phy,
            self.hpd,
            ATOM_TRANSMITTER_ACTION_SETUP_VSEMPH,
            dplaneset,
            self.lanes,
            self.symclk_10khz,
            CONNECTOR_OBJECT_ID_DISPLAYPORT as u8,
        );
        for _ in 0..self.lanes {
            self.micro.send(self.p, self.ips, &command).await?;
        }
        Ok(())
    }
}
