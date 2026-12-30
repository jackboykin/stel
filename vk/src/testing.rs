use std::cell::Cell;

use stel_core::discovery::parse_discovery_binary;
use stel_core::error::{Error, ErrorKind};
use stel_core::pm4::Pm4Builder;
use stel_core::props::DeviceProps;

use super::gfx12::regs::{Regs, Shadow};

pub(crate) fn navi48() -> DeviceProps {
    let mut props = DeviceProps::new();
    parse_discovery_binary(
        include_bytes!("../../core/testdata/navi48-discovery.bin"),
        &mut props,
    )
    .unwrap();
    props
}

pub(crate) fn recorded(
    shadow: &mut Shadow,
    f: impl FnOnce(&mut Regs) -> Result<(), Error>,
) -> Vec<u32> {
    let mut buf = [0; 1024];
    let mut p = Pm4Builder::new(&mut buf);
    f(&mut Regs::new(&mut p, &navi48().ips, shadow)).unwrap();
    p.dwords().to_vec()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Packet<'a> {
    pub header: u32,
    pub op: u32,
    pub body: &'a [u32],
}

pub(crate) fn packets(dw: &[u32]) -> Vec<Packet<'_>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < dw.len() {
        let n = ((dw[i] >> 16) & 0x3fff) as usize + 1;
        out.push(Packet {
            header: dw[i],
            op: (dw[i] >> 8) & 0xff,
            body: &dw[i + 1..i + 1 + n],
        });
        i += 1 + n;
    }
    out
}

thread_local! {
    pub(crate) static CARD: Cell<Option<super::Card>> = const { Cell::new(None) };
}

#[unsafe(no_mangle)]
fn stel_open_card() -> Result<super::Card, Error> {
    CARD.take()
        .ok_or(ErrorKind::Unsupported.at("card in a test", 0u32, 0u32))
}
