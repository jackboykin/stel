use super::discovery_defs::SMUIO_HWID;
use super::error::{Error, ErrorKind};
use super::le::Le;
use super::nbif::v6_3_1 as nbif6;
use super::platform::{Platform, rreg32, wreg32};
use super::props::{ConnectorKind, IpTable};
use super::smuio::v14_0_2_regs::{ROM_DATA, ROM_INDEX};
use super::vbios_defs::{
    ATOM_CONNECTOR_SPEED_UPTO, ATOM_DATA_TABLES_DISPLAYOBJECTINFO, ATOM_DATA_TABLES_GPIO_PIN_LUT,
    ATOM_HPD_INT_RECORD_TYPE, ATOM_I2C_RECORD_TYPE, ATOM_RECORD_END_TYPE, ATOM_RECORD_RECORD_SIZE,
    ATOM_RECORD_RECORD_TYPE, ATOM_RECORD_SIZE, ATOM_ROM_HEADER_ATOM_BIOS_STRING,
    ATOM_ROM_HEADER_MASTERDATATABLE_OFFSET, ATOM_TABLE_CONTENT_REVISION,
    ATOM_TABLE_FORMAT_REVISION, ATOM_TABLE_SIZE, ATOM_TABLE_STRUCTURESIZE,
    CONNECTOR_OBJECT_ID_DISPLAYPORT, CONNECTOR_OBJECT_ID_HDMI_TYPE_A,
    DISPLAY_OBJECT_INFO_DISPLAY_PATH, DISPLAY_OBJECT_INFO_NUMBER_OF_PATH,
    DISPLAY_PATH_DISP_RECORDOFFSET, DISPLAY_PATH_DISPLAY_OBJID, DISPLAY_PATH_ENCODEROBJID,
    DISPLAY_PATH_SIZE, ENCODER_OBJECT_ID_INTERNAL_UNIPHY, ENCODER_OBJECT_ID_INTERNAL_UNIPHY1,
    ENCODER_OBJECT_ID_INTERNAL_UNIPHY2, ENCODER_OBJECT_ID_INTERNAL_UNIPHY3, ENUM_ID_MASK,
    ENUM_ID_SHIFT, GPIO_PIN_DATA_A_REG_INDEX, GPIO_PIN_GPIO_BITSHIFT, GPIO_PIN_GPIO_ID,
    GPIO_PIN_LUT_GPIO_PIN, GPIO_PIN_SIZE, GRAPH_OBJECT_TYPE_CONNECTOR, GRAPH_OBJECT_TYPE_ENCODER,
    HPD_RECORD_PIN_ID, HPD_RECORD_SIZE, I2C_HW_CAP, I2C_RECORD_I2C_ID, I2C_RECORD_SIZE,
    OBJECT_ID_MASK, OBJECT_TYPE_MASK, OBJECT_TYPE_SHIFT, OFFSET_TO_ATOM_ROM_HEADER_POINTER,
    OFFSET_TO_ATOM_ROM_IMAGE_SIZE, SPEED_RECORD_CONNECTOR_MAX_SPEED, SPEED_RECORD_SIZE,
};

pub(crate) const MAX_BYTES: usize = (u8::MAX as usize) << 9;

const STARTS: [u8; 2] = [0x55, 0xaa];
const MAGIC: &[u8] = b"ATOM";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pin {
    pub(crate) dword: u32,
    pub(crate) bit: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Path {
    pub(crate) kind: ConnectorKind,
    pub(crate) phy: u8,
    pub(crate) ddc: Option<Pin>,
    pub(crate) hpd: Option<Pin>,
    pub(crate) max_mhz: u32,
}

fn table<'a>(image: &Le<'a>, at: usize) -> Result<(Le<'a>, [u8; 2]), Error> {
    let size = image.view(at)?.u16(ATOM_TABLE_STRUCTURESIZE)?.into();
    if at == 0 || size < ATOM_TABLE_SIZE {
        return Err(image.fail("atom table and its size", at, size));
    }
    let t = image.part(at, size)?;
    let revision = [
        t.u8(ATOM_TABLE_FORMAT_REVISION)?,
        t.u8(ATOM_TABLE_CONTENT_REVISION)?,
    ];
    Ok((t, revision))
}

fn length(head: &Le<'_>) -> Result<usize, Error> {
    let starts = head.bytes(0, STARTS.len())?;
    let len = usize::from(head.u8(OFFSET_TO_ATOM_ROM_IMAGE_SIZE)?) << 9;
    if starts != STARTS || len == 0 {
        let read = u16::from_le_bytes([starts[0], starts[1]]);
        return Err(head.fail("vbios image start", 0, read).want(0xaa55u16));
    }
    Ok(len)
}

#[derive(Clone, Copy)]
pub(crate) struct Vbios<'a> {
    image: Le<'a>,
    data_tables: Le<'a>,
}

impl<'a> Vbios<'a> {
    pub(crate) fn read<P: Platform>(
        p: &P,
        ips: &IpTable,
        buf: &'a mut [u8],
    ) -> Result<Self, Error> {
        let index = ips.reg_offset(SMUIO_HWID, ROM_INDEX)?;
        let data = ips.reg_offset(SMUIO_HWID, ROM_DATA)?;
        wreg32(p, index, nbif6::vbios_rom_offset(p, ips)?);
        let first = rreg32(p, data).to_le_bytes();
        let len = length(&Le::new(&first, ErrorKind::VbiosInvalid))?;
        let size = buf.len();
        let image = buf.get_mut(..len).ok_or(
            ErrorKind::InvalidArgument
                .at("vbios buffer length", 0u8, size)
                .want(len),
        )?;
        let mut words = image.as_chunks_mut::<4>().0.iter_mut();
        if let Some(word) = words.next() {
            *word = first;
        }
        for word in words {
            *word = rreg32(p, data).to_le_bytes();
        }
        Self::new(image)
    }

    pub(crate) fn new(bytes: &'a [u8]) -> Result<Self, Error> {
        let whole = Le::new(bytes, ErrorKind::VbiosInvalid);
        let len = length(&whole)?;
        let image = whole.part(0, len)?;
        let sum = (whole.bytes(0, len)?.iter()).fold(0u8, |sum, &b| sum.wrapping_add(b));
        if sum != 0 {
            return Err(image.fail("byte sum of vbios image", 0, sum).want(0u8));
        }
        let (header, [format, content]) =
            table(&image, image.u16(OFFSET_TO_ATOM_ROM_HEADER_POINTER)?.into())?;
        let magic = header.bytes(ATOM_ROM_HEADER_ATOM_BIOS_STRING, MAGIC.len())?;
        if magic != MAGIC || format != 2 || content < 2 {
            let read = u16::from_be_bytes([format, content]);
            return Err(header.fail("atom rom header and its revision", 0, read));
        }
        let at = header.u16(ATOM_ROM_HEADER_MASTERDATATABLE_OFFSET)?;
        let (data_tables, _) = table(&image, at.into())?;
        Ok(Self { image, data_tables })
    }

    pub(crate) fn image(&self) -> Result<&'a [u8], Error> {
        self.image.bytes(0, self.image.len())
    }

    fn data_table(&self, entry: usize) -> Result<(Le<'a>, [u8; 2]), Error> {
        table(&self.image, self.data_tables.u16(entry)?.into())
    }

    fn pin(&self, id: u8) -> Result<Option<Pin>, Error> {
        let (lut, revision) = self.data_table(ATOM_DATA_TABLES_GPIO_PIN_LUT)?;
        if revision != [2, 1] {
            let read = u16::from_be_bytes(revision);
            return Err(lut.fail("gpio pin table revision", 0, read).want(0x0201u16));
        }
        let pins = lut.len().saturating_sub(GPIO_PIN_LUT_GPIO_PIN) / GPIO_PIN_SIZE;
        for i in 0..pins {
            let pin = lut.part(GPIO_PIN_LUT_GPIO_PIN + i * GPIO_PIN_SIZE, GPIO_PIN_SIZE)?;
            if pin.u8(GPIO_PIN_GPIO_ID)? == id {
                return Ok(Some(Pin {
                    dword: pin.u32(GPIO_PIN_DATA_A_REG_INDEX)?,
                    bit: pin.u8(GPIO_PIN_GPIO_BITSHIFT)?,
                }));
            }
        }
        Ok(None)
    }

    pub(crate) fn paths(
        &self,
        mut each: impl FnMut(Path) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let (objects, revision) = self.data_table(ATOM_DATA_TABLES_DISPLAYOBJECTINFO)?;
        if revision != [1, 5] {
            let read = u16::from_be_bytes(revision);
            return Err(objects
                .fail("display object table revision", 0, read)
                .want(0x0105u16));
        }
        for i in 0..usize::from(objects.u8(DISPLAY_OBJECT_INFO_NUMBER_OF_PATH)?) {
            let at = DISPLAY_OBJECT_INFO_DISPLAY_PATH + i * DISPLAY_PATH_SIZE;
            let path = objects.part(at, DISPLAY_PATH_SIZE)?;
            let kind = connector_kind(path.u16(DISPLAY_PATH_DISPLAY_OBJID)?);
            let phy = phy(path.u16(DISPLAY_PATH_ENCODEROBJID)?);
            let (Some(kind), Some(phy)) = (kind, phy) else {
                continue;
            };
            let mut found = Path {
                kind,
                phy,
                ddc: None,
                hpd: None,
                max_mhz: 0,
            };
            let records = usize::from(path.u16(DISPLAY_PATH_DISP_RECORDOFFSET)?);
            let mut next = (records != 0).then_some(records);
            while let Some(at) = next {
                let header = objects.part(at, ATOM_RECORD_SIZE)?;
                let kind = header.u8(ATOM_RECORD_RECORD_TYPE)?;
                let size = usize::from(header.u8(ATOM_RECORD_RECORD_SIZE)?);
                if kind == ATOM_RECORD_END_TYPE || size == 0 {
                    break;
                }
                let record = objects.part(at, size)?;
                match kind {
                    ATOM_I2C_RECORD_TYPE => {
                        let id = record.part(0, I2C_RECORD_SIZE)?.u8(I2C_RECORD_I2C_ID)?;
                        if id & I2C_HW_CAP != 0 {
                            found.ddc = self.pin(id)?;
                        }
                    }
                    ATOM_HPD_INT_RECORD_TYPE => {
                        let id = record.part(0, HPD_RECORD_SIZE)?.u8(HPD_RECORD_PIN_ID)?;
                        found.hpd = self.pin(id)?;
                    }
                    ATOM_CONNECTOR_SPEED_UPTO => {
                        let speed = record.part(0, SPEED_RECORD_SIZE)?;
                        found.max_mhz = speed.u32(SPEED_RECORD_CONNECTOR_MAX_SPEED)?;
                    }
                    _ => {}
                }
                next = Some(at + size);
            }
            each(found)?;
        }
        Ok(())
    }
}

fn object(id: u16) -> [u16; 3] {
    [
        (id & OBJECT_TYPE_MASK) >> OBJECT_TYPE_SHIFT,
        id & OBJECT_ID_MASK,
        (id & ENUM_ID_MASK) >> ENUM_ID_SHIFT,
    ]
}

fn connector_kind(id: u16) -> Option<ConnectorKind> {
    match object(id) {
        [
            GRAPH_OBJECT_TYPE_CONNECTOR,
            CONNECTOR_OBJECT_ID_DISPLAYPORT,
            _,
        ] => Some(ConnectorKind::DisplayPort),
        [
            GRAPH_OBJECT_TYPE_CONNECTOR,
            CONNECTOR_OBJECT_ID_HDMI_TYPE_A,
            _,
        ] => Some(ConnectorKind::HdmiA),
        _ => None,
    }
}

fn phy(id: u16) -> Option<u8> {
    let [kind, uniphy, which] = object(id);
    let pair = match uniphy {
        ENCODER_OBJECT_ID_INTERNAL_UNIPHY => 0,
        ENCODER_OBJECT_ID_INTERNAL_UNIPHY1 => 1,
        ENCODER_OBJECT_ID_INTERNAL_UNIPHY2 => 2,
        ENCODER_OBJECT_ID_INTERNAL_UNIPHY3 => 3,
        _ => return None,
    };
    match (kind, pair, which) {
        (GRAPH_OBJECT_TYPE_ENCODER, _, 1) => Some(pair * 2),
        (GRAPH_OBJECT_TYPE_ENCODER, 0..=2, 2) => Some(pair * 2 + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::super::error::ErrorKind;
    use super::super::mock::NAVI48_VBIOS;
    use super::super::props::ConnectorKind::{DisplayPort, HdmiA};
    use super::{Path, Pin, Vbios};

    fn paths(image: &[u8]) -> Vec<Path> {
        let mut found = Vec::new();
        let vbios = Vbios::new(image).expect("the image is whole");
        vbios
            .paths(|path| {
                found.push(path);
                Ok(())
            })
            .expect("its tables read");
        found
    }

    #[test]
    fn a_navi_48s_four_connectors_are_read_with_their_pins() {
        let path = |kind, phy, ddc, hpd_bit, max_mhz| Path {
            kind,
            phy,
            ddc: Some(Pin { dword: ddc, bit: 8 }),
            hpd: Some(Pin {
                dword: 0x5db5,
                bit: hpd_bit,
            }),
            max_mhz,
        };
        assert_eq!(
            paths(NAVI48_VBIOS),
            [
                path(DisplayPort, 0, 0x5d99, 0, 13500),
                path(DisplayPort, 1, 0x5d95, 8, 13500),
                path(DisplayPort, 2, 0x5d91, 16, 13500),
                path(HdmiA, 3, 0x5d9d, 24, 12000),
            ]
        );
    }

    #[test]
    fn an_image_is_read_no_further_than_it_says_it_is() {
        let mut longer = NAVI48_VBIOS.to_vec();
        longer.extend([0xa5; 64]);
        assert_eq!(paths(&longer), paths(NAVI48_VBIOS));
    }

    #[test]
    fn an_image_with_a_byte_turned_is_refused() {
        for at in [0, 1, 2, 0x48, 0x54, NAVI48_VBIOS.len() - 1] {
            let mut turned = NAVI48_VBIOS.to_vec();
            turned[at] ^= 0x10;
            let refused = Vbios::new(&turned).err().map(|e| e.kind);
            assert_eq!(refused, Some(ErrorKind::VbiosInvalid), "byte {at:#x}");
        }
    }

    #[test]
    fn an_image_cut_short_is_refused() {
        for len in [0, 1, 3, 0x48, NAVI48_VBIOS.len() - 1] {
            let refused = Vbios::new(&NAVI48_VBIOS[..len]).err().map(|e| e.kind);
            assert_eq!(refused, Some(ErrorKind::VbiosInvalid), "{len} bytes");
        }
    }

    #[test]
    fn a_table_that_leads_out_of_the_image_is_refused() {
        let summed = |mut image: Vec<u8>| {
            let sum = image.iter().fold(0u8, |sum, &b| sum.wrapping_add(b));
            image[0x21] = image[0x21].wrapping_sub(sum);
            image
        };
        let word =
            |image: &[u8], at: usize| usize::from(u16::from_le_bytes([image[at], image[at + 1]]));
        let header = word(NAVI48_VBIOS, 0x48);
        let tables = word(NAVI48_VBIOS, header + 32);
        let objects = word(NAVI48_VBIOS, tables + 48);
        for at in [tables + 48, objects + 8 + 2] {
            let mut image = NAVI48_VBIOS.to_vec();
            image[at..at + 2].copy_from_slice(&0xfff0u16.to_le_bytes());
            let image = summed(image);
            let vbios = Vbios::new(&image).expect("the image sums to zero");
            let refused = vbios.paths(|_| Ok(())).err().map(|e| e.kind);
            assert_eq!(refused, Some(ErrorKind::VbiosInvalid), "word at {at:#x}");
        }
    }
}
