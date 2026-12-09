use super::error::{Error, ErrorKind};
use super::fw_defs::{
    COMMON_HDR_CRC32, COMMON_HDR_HEADER_SIZE_BYTES, COMMON_HDR_HEADER_VERSION_MAJOR,
    COMMON_HDR_HEADER_VERSION_MINOR, COMMON_HDR_IP_VERSION_MAJOR, COMMON_HDR_IP_VERSION_MINOR,
    COMMON_HDR_SIZE, COMMON_HDR_SIZE_BYTES, COMMON_HDR_UCODE_ARRAY_OFFSET_BYTES,
    COMMON_HDR_UCODE_SIZE_BYTES, COMMON_HDR_UCODE_VERSION, DMCUB_HDR_V1_0_BSS_DATA_BYTES,
    DMCUB_HDR_V1_0_INST_CONST_BYTES, DMUB_FW_META_FW_REGION_SIZE, DMUB_FW_META_FW_VERSION,
    DMUB_FW_META_MAGIC, DMUB_FW_META_MAGIC_VALUE, DMUB_FW_META_SHARED_STATE_SIZE,
    DMUB_FW_META_SIZE, DMUB_FW_META_TRACE_BUFFER_SIZE, GFX_HDR_V2_0_DATA_OFFSET_BYTES,
    GFX_HDR_V2_0_DATA_SIZE_BYTES, GFX_HDR_V2_0_UCODE_OFFSET_BYTES, GFX_HDR_V2_0_UCODE_SIZE_BYTES,
    GFX_HDR_V2_0_UCODE_START_ADDR_HI, GFX_HDR_V2_0_UCODE_START_ADDR_LO,
    IMU_HDR_V1_0_IMU_DRAM_UCODE_SIZE_BYTES, IMU_HDR_V1_0_IMU_IRAM_UCODE_SIZE_BYTES,
    MES_HDR_V1_0_MES_DATA_START_ADDR_HI, MES_HDR_V1_0_MES_DATA_START_ADDR_LO,
    MES_HDR_V1_0_MES_UC_START_ADDR_HI, MES_HDR_V1_0_MES_UC_START_ADDR_LO,
    MES_HDR_V1_0_MES_UCODE_DATA_OFFSET_BYTES, MES_HDR_V1_0_MES_UCODE_DATA_SIZE_BYTES,
    MES_HDR_V1_0_MES_UCODE_OFFSET_BYTES, MES_HDR_V1_0_MES_UCODE_SIZE_BYTES,
    MES_HDR_V1_0_MES_UCODE_VERSION, PSP_BIN_DESC_FW_TYPE, PSP_BIN_DESC_FW_VERSION,
    PSP_BIN_DESC_OFFSET_BYTES, PSP_BIN_DESC_SIZE, PSP_BIN_DESC_SIZE_BYTES, PSP_FOOTER_BYTES_256,
    PSP_HDR_V2_0_PSP_FW_BIN, PSP_HDR_V2_0_PSP_FW_BIN_COUNT, PSP_HDR_V2_1_PSP_FW_BIN,
    RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_OFFSET_BYTES, RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_SIZE_BYTES,
    RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_OFFSET_BYTES, RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_SIZE_BYTES,
    RLC_HDR_V2_2_RLC_DRAM_UCODE_OFFSET_BYTES, RLC_HDR_V2_2_RLC_DRAM_UCODE_SIZE_BYTES,
    RLC_HDR_V2_2_RLC_IRAM_UCODE_OFFSET_BYTES, RLC_HDR_V2_2_RLC_IRAM_UCODE_SIZE_BYTES,
    SDMA_HDR_V3_0_UCODE_SIZE_BYTES,
};
use super::le::Le;
use super::mes::v12_api_defs::AMDGPU_MES_VERSION_MASK;

#[derive(Debug, Clone, Copy)]
pub struct CommonHeader {
    pub size_bytes: u32,
    pub header_size_bytes: u32,
    pub header_version_major: u16,
    pub header_version_minor: u16,
    pub ip_version_major: u16,
    pub ip_version_minor: u16,
    pub ucode_version: u32,
    pub ucode_size_bytes: u32,
    pub ucode_array_offset_bytes: u32,
    pub crc32: u32,
}

impl CommonHeader {
    pub const SIZE: usize = COMMON_HDR_SIZE;

    pub fn parse(blob: &[u8]) -> Result<Self, Error> {
        fw(blob).bytes(0, Self::SIZE)?;
        let size_bytes = u32_le(blob, COMMON_HDR_SIZE_BYTES)?;
        let header_size_bytes = u32_le(blob, COMMON_HDR_HEADER_SIZE_BYTES)?;
        if (header_size_bytes as usize) < Self::SIZE || (header_size_bytes as usize) > blob.len() {
            return Err(ErrorKind::FirmwareMalformed
                .at(
                    "header size within blob",
                    COMMON_HDR_HEADER_SIZE_BYTES,
                    header_size_bytes,
                )
                .want(blob.len()));
        }
        Ok(Self {
            size_bytes,
            header_size_bytes,
            header_version_major: u16_le(blob, COMMON_HDR_HEADER_VERSION_MAJOR)?,
            header_version_minor: u16_le(blob, COMMON_HDR_HEADER_VERSION_MINOR)?,
            ip_version_major: u16_le(blob, COMMON_HDR_IP_VERSION_MAJOR)?,
            ip_version_minor: u16_le(blob, COMMON_HDR_IP_VERSION_MINOR)?,
            ucode_version: u32_le(blob, COMMON_HDR_UCODE_VERSION)?,
            ucode_size_bytes: u32_le(blob, COMMON_HDR_UCODE_SIZE_BYTES)?,
            ucode_array_offset_bytes: u32_le(blob, COMMON_HDR_UCODE_ARRAY_OFFSET_BYTES)?,
            crc32: u32_le(blob, COMMON_HDR_CRC32)?,
        })
    }

    fn require_major(&self, want: u16) -> Result<(), Error> {
        if self.header_version_major != want {
            return Err(ErrorKind::FirmwareMalformed
                .at(
                    "header major version",
                    COMMON_HDR_HEADER_VERSION_MAJOR,
                    self.header_version_major,
                )
                .want(want));
        }
        Ok(())
    }

    pub fn payload<'a>(&self, blob: &'a [u8]) -> Result<&'a [u8], Error> {
        slice_range(
            blob,
            self.ucode_array_offset_bytes as usize,
            self.ucode_size_bytes as usize,
        )
    }
}

/// One sub-binary inside a PSP v2.x multi-entry blob (`psp_*_sos.bin`).
///
/// `offset_bytes` is relative to `common.ucode_array_offset_bytes`
/// (`amdgpu_psp.c:4029-4031`).
#[derive(Debug, Clone, Copy, Default)]
pub struct PspBinEntry {
    pub fw_type: u32,
    pub fw_version: u32,
    pub offset_bytes: u32,
    pub size_bytes: u32,
}

pub const MAX_PSP_ENTRIES: usize = 32;

#[derive(Debug, Clone, Copy)]
pub struct PspPackage {
    pub common: CommonHeader,
    table_start: usize,
    pub count: usize,
}

impl PspPackage {
    pub fn parse(blob: &[u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(2)?;
        let count = u32_le(blob, PSP_HDR_V2_0_PSP_FW_BIN_COUNT)? as usize;
        if count == 0 || count > MAX_PSP_ENTRIES {
            return Err(ErrorKind::FirmwareMalformed
                .at("psp sub-binary count", PSP_HDR_V2_0_PSP_FW_BIN_COUNT, count)
                .want(MAX_PSP_ENTRIES));
        }
        let table_start = if common.header_version_minor >= 1 {
            PSP_HDR_V2_1_PSP_FW_BIN
        } else {
            PSP_HDR_V2_0_PSP_FW_BIN
        };
        let package = Self {
            common,
            table_start,
            count,
        };
        package.each(blob, |e| {
            package.payload(blob, &e)?;
            Ok(false)
        })?;
        Ok(package)
    }

    pub fn find(&self, blob: &[u8], fw_type: u32) -> Result<Option<PspBinEntry>, Error> {
        let mut found = None;
        self.each(blob, |e| {
            let hit = e.fw_type == fw_type;
            if hit {
                found = Some(e);
            }
            Ok(hit)
        })?;
        Ok(found)
    }

    /// Each sub-binary's descriptor in order, until `f` says to stop.
    fn each(
        &self,
        blob: &[u8],
        mut f: impl FnMut(PspBinEntry) -> Result<bool, Error>,
    ) -> Result<(), Error> {
        let mut d = fw(blob).view(self.table_start)?;
        for _ in 0..self.count {
            let entry = PspBinEntry {
                fw_type: d.u32(PSP_BIN_DESC_FW_TYPE)?,
                fw_version: d.u32(PSP_BIN_DESC_FW_VERSION)?,
                offset_bytes: d.u32(PSP_BIN_DESC_OFFSET_BYTES)?,
                size_bytes: d.u32(PSP_BIN_DESC_SIZE_BYTES)?,
            };
            if f(entry)? {
                break;
            }
            d = d.view(PSP_BIN_DESC_SIZE)?;
        }
        Ok(())
    }

    fn payload<'a>(&self, blob: &'a [u8], e: &PspBinEntry) -> Result<&'a [u8], Error> {
        let at =
            (self.common.ucode_array_offset_bytes as usize).saturating_add(e.offset_bytes as usize);
        slice_range(blob, at, e.size_bytes as usize)
    }

    pub fn entry_bytes<'a>(&self, blob: &'a [u8], fw_type: u32) -> Result<Option<&'a [u8]>, Error> {
        let Some(e) = self.find(blob, fw_type)? else {
            return Ok(None);
        };
        Ok(Some(self.payload(blob, &e)?))
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SmcImage<'a> {
    pub common: CommonHeader,
    pub payload: &'a [u8],
}

impl<'a> SmcImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        let payload = common.payload(blob)?;
        Ok(Self { common, payload })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SdmaImage<'a> {
    pub common: CommonHeader,
    pub th0: &'a [u8],
}

impl<'a> SdmaImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        let base = common.ucode_array_offset_bytes as usize;
        match common.header_version_major {
            // sdma_firmware_header_v3_0 (`amdgpu_ucode.c:901-905`): RS64 single payload.
            3 => {
                let ucode_sz = u32_le(blob, SDMA_HDR_V3_0_UCODE_SIZE_BYTES)? as usize;
                let th0 = slice_range(blob, base, ucode_sz)?;
                Ok(Self { common, th0 })
            }
            v => Err(ErrorKind::FirmwareMalformed
                .at(
                    "sdma header major version",
                    COMMON_HDR_HEADER_VERSION_MAJOR,
                    v,
                )
                .want(3u16)),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ImuImage<'a> {
    pub common: CommonHeader,
    pub iram: &'a [u8],
    pub dram: &'a [u8],
}

impl<'a> ImuImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(1)?;
        let iram_size = u32_le(blob, IMU_HDR_V1_0_IMU_IRAM_UCODE_SIZE_BYTES)? as usize;
        let dram_size = u32_le(blob, IMU_HDR_V1_0_IMU_DRAM_UCODE_SIZE_BYTES)? as usize;
        let base = common.ucode_array_offset_bytes as usize;
        let iram = slice_range(blob, base, iram_size)?;
        let dram = slice_range(blob, base + iram_size, dram_size)?;
        Ok(Self { common, iram, dram })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RlcImage<'a> {
    pub common: CommonHeader,
    pub rlc_g: &'a [u8],
    pub gpm: Option<&'a [u8]>,
    pub srm: Option<&'a [u8]>,
    pub iram: Option<&'a [u8]>,
    pub dram_boot: Option<&'a [u8]>,
}

impl<'a> RlcImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(2)?;
        let rlc_g = common.payload(blob)?;

        let (gpm, srm) = if common.header_version_minor >= 1 {
            let gpm_sz = u32_le(blob, RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_SIZE_BYTES)? as usize;
            let gpm_off = u32_le(blob, RLC_HDR_V2_1_SAVE_RESTORE_LIST_GPM_OFFSET_BYTES)? as usize;
            let srm_sz = u32_le(blob, RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_SIZE_BYTES)? as usize;
            let srm_off = u32_le(blob, RLC_HDR_V2_1_SAVE_RESTORE_LIST_SRM_OFFSET_BYTES)? as usize;
            (
                opt_slice(blob, gpm_off, gpm_sz)?,
                opt_slice(blob, srm_off, srm_sz)?,
            )
        } else {
            (None, None)
        };

        let (iram, dram_boot) = if common.header_version_minor >= 2 {
            let iram_sz = u32_le(blob, RLC_HDR_V2_2_RLC_IRAM_UCODE_SIZE_BYTES)? as usize;
            let iram_off = u32_le(blob, RLC_HDR_V2_2_RLC_IRAM_UCODE_OFFSET_BYTES)? as usize;
            let dram_sz = u32_le(blob, RLC_HDR_V2_2_RLC_DRAM_UCODE_SIZE_BYTES)? as usize;
            let dram_off = u32_le(blob, RLC_HDR_V2_2_RLC_DRAM_UCODE_OFFSET_BYTES)? as usize;
            (
                opt_slice(blob, iram_off, iram_sz)?,
                opt_slice(blob, dram_off, dram_sz)?,
            )
        } else {
            (None, None)
        };

        Ok(Self {
            common,
            rlc_g,
            gpm,
            srm,
            iram,
            dram_boot,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct GfxRs64Image<'a> {
    pub common: CommonHeader,
    pub ucode_start_addr: u64,
    pub code: &'a [u8],
    pub data: &'a [u8],
}

impl<'a> GfxRs64Image<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(2)?;
        let code_sz = u32_le(blob, GFX_HDR_V2_0_UCODE_SIZE_BYTES)? as usize;
        let code_off = u32_le(blob, GFX_HDR_V2_0_UCODE_OFFSET_BYTES)? as usize;
        let data_sz = u32_le(blob, GFX_HDR_V2_0_DATA_SIZE_BYTES)? as usize;
        let data_off = u32_le(blob, GFX_HDR_V2_0_DATA_OFFSET_BYTES)? as usize;
        let start_lo = u32_le(blob, GFX_HDR_V2_0_UCODE_START_ADDR_LO)? as u64;
        let start_hi = u32_le(blob, GFX_HDR_V2_0_UCODE_START_ADDR_HI)? as u64;
        let code = slice_range(blob, code_off, code_sz)?;
        let data = slice_range(blob, data_off, data_sz)?;
        Ok(Self {
            common,
            ucode_start_addr: start_lo | (start_hi << 32),
            code,
            data,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MesImage<'a> {
    pub common: CommonHeader,
    pub mes_ucode_version: u32,
    pub ucode_start_addr: u64,
    pub data_start_addr: u64,
    pub code: &'a [u8],
    pub data: &'a [u8],
}

impl<'a> MesImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(1)?;
        let mes_ucode_version = u32_le(blob, MES_HDR_V1_0_MES_UCODE_VERSION)?;
        let code_sz = u32_le(blob, MES_HDR_V1_0_MES_UCODE_SIZE_BYTES)? as usize;
        let code_off = u32_le(blob, MES_HDR_V1_0_MES_UCODE_OFFSET_BYTES)? as usize;
        let data_sz = u32_le(blob, MES_HDR_V1_0_MES_UCODE_DATA_SIZE_BYTES)? as usize;
        let data_off = u32_le(blob, MES_HDR_V1_0_MES_UCODE_DATA_OFFSET_BYTES)? as usize;
        let uc_lo = u32_le(blob, MES_HDR_V1_0_MES_UC_START_ADDR_LO)? as u64;
        let uc_hi = u32_le(blob, MES_HDR_V1_0_MES_UC_START_ADDR_HI)? as u64;
        let data_lo = u32_le(blob, MES_HDR_V1_0_MES_DATA_START_ADDR_LO)? as u64;
        let data_hi = u32_le(blob, MES_HDR_V1_0_MES_DATA_START_ADDR_HI)? as u64;
        let code = slice_range(blob, code_off, code_sz)?;
        let data = slice_range(blob, data_off, data_sz)?;
        // amdgpu_mes_init_microcode reads fw_version from dword 24 of the code
        // payload (`code[96..100] & AMDGPU_MES_VERSION_MASK`); uni_mes leaves
        // header.mes_ucode_version = 0.
        let fw_version = if code.len() >= 100 {
            u32_le(code, 96)? & AMDGPU_MES_VERSION_MASK
        } else {
            mes_ucode_version & AMDGPU_MES_VERSION_MASK
        };
        Ok(Self {
            common,
            mes_ucode_version: if fw_version != 0 {
                fw_version
            } else {
                mes_ucode_version & AMDGPU_MES_VERSION_MASK
            },
            ucode_start_addr: uc_lo | (uc_hi << 32),
            data_start_addr: data_lo | (data_hi << 32),
            code,
            data,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct MicroImage<'a> {
    pub version: u32,
    pub code: &'a [u8],
    pub state_bytes: u32,
    pub trace_bytes: u32,
    pub shared_bytes: u32,
}

impl<'a> MicroImage<'a> {
    pub fn parse(blob: &'a [u8]) -> Result<Self, Error> {
        let common = CommonHeader::parse(blob)?;
        common.require_major(1)?;
        let data = u32_le(blob, DMCUB_HDR_V1_0_BSS_DATA_BYTES)?;
        if data != 0 {
            return Err(fw(blob)
                .fail(
                    "microcontroller image's own data",
                    DMCUB_HDR_V1_0_BSS_DATA_BYTES,
                    data,
                )
                .want(0u8));
        }
        let code = slice_range(
            blob,
            common.ucode_array_offset_bytes as usize,
            u32_le(blob, DMCUB_HDR_V1_0_INST_CONST_BYTES)? as usize,
        )?;
        // Metadata ends up to 15 bytes before the PSP footer (`dmub_get_fw_meta_info`).
        let says = (0..16)
            .filter_map(|short| {
                let end = code
                    .len()
                    .checked_sub(PSP_FOOTER_BYTES_256.wrapping_add(short))?;
                let says = fw(code.get(end.checked_sub(DMUB_FW_META_SIZE)?..end)?);
                (says.u32(DMUB_FW_META_MAGIC_VALUE) == Ok(DMUB_FW_META_MAGIC)).then_some(says)
            })
            .next()
            .ok_or(fw(blob).fail("microcontroller image's word of itself", code.len(), 0u8))?;
        Ok(Self {
            version: says.u32(DMUB_FW_META_FW_VERSION)?,
            code,
            state_bytes: says.u32(DMUB_FW_META_FW_REGION_SIZE)?,
            trace_bytes: says.u32(DMUB_FW_META_TRACE_BUFFER_SIZE)?,
            shared_bytes: says.u32(DMUB_FW_META_SHARED_STATE_SIZE)?,
        })
    }
}

fn opt_slice(blob: &[u8], off: usize, len: usize) -> Result<Option<&[u8]>, Error> {
    if len == 0 {
        return Ok(None);
    }
    Ok(Some(slice_range(blob, off, len)?))
}

fn fw(blob: &[u8]) -> Le<'_> {
    Le::new(blob, ErrorKind::FirmwareMalformed)
}

fn slice_range(blob: &[u8], off: usize, len: usize) -> Result<&[u8], Error> {
    fw(blob).bytes(off, len)
}

fn u16_le(buf: &[u8], off: usize) -> Result<u16, Error> {
    fw(buf).u16(off)
}

fn u32_le(buf: &[u8], off: usize) -> Result<u32, Error> {
    fw(buf).u32(off)
}
