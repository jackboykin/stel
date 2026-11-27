use super::discovery_defs::{
    ATHUB_HWID, DF_HWID, DMU_HWID, GC_HWID, HDP_HWID, LSDMA_HWID, MMHUB_HWID, MP0_HWID, MP1_HWID,
    NBIF_HWID, OSSSYS_HWID, PCIE_HWID, SDMA0_HWID, SDMA1_HWID, SMUIO_HWID, THM_HWID, UMC_HWID,
    UVD_HWID,
};
use super::error::{Error, ErrorKind};

pub const MAX_BASE_SEGMENTS: usize = 6;
pub const MAX_IP_ENTRIES: usize = 32;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(C)]
pub struct IpVersion {
    pub major: u8,
    pub minor: u8,
    pub revision: u8,
}

impl IpVersion {
    pub const fn new(major: u8, minor: u8, revision: u8) -> Self {
        Self {
            major,
            minor,
            revision,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct IpEntry {
    pub hw_id: u16,
    pub instance: u8,
    pub version: IpVersion,
    pub num_bases: u8,
    pub pad: u8,
    pub bases: [u32; MAX_BASE_SEGMENTS],
}

#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct IpTable {
    entries: [IpEntry; MAX_IP_ENTRIES],
    count: u32,
}

impl Default for IpTable {
    fn default() -> Self {
        Self::new()
    }
}

impl IpTable {
    pub const fn new() -> Self {
        Self {
            entries: [IpEntry {
                hw_id: 0,
                instance: 0,
                version: IpVersion::new(0, 0, 0),
                num_bases: 0,
                pad: 0,
                bases: [0; MAX_BASE_SEGMENTS],
            }; MAX_IP_ENTRIES],
            count: 0,
        }
    }

    pub fn clear(&mut self) {
        self.count = 0;
    }

    pub fn push(&mut self, entry: IpEntry) -> bool {
        if self.count as usize >= MAX_IP_ENTRIES {
            return false;
        }
        self.entries[self.count as usize] = entry;
        self.count += 1;
        true
    }

    pub fn entries(&self) -> &[IpEntry] {
        &self.entries[..self.count as usize]
    }

    pub fn find(&self, hw_id: u16, instance: u8) -> Option<&IpEntry> {
        self.entries[..self.count as usize]
            .iter()
            .find(|e| e.hw_id == hw_id && e.instance == instance)
    }

    pub fn version(&self, hw_id: u16, instance: u8) -> Option<IpVersion> {
        self.find(hw_id, instance).map(|e| e.version)
    }

    pub fn reg_offset(&self, hw_id: u16, reg: (u8, u32)) -> Result<u32, Error> {
        let entry = self
            .find(hw_id, 0)
            .ok_or(ErrorKind::UnsupportedHardware.at("ip block in discovery", hw_id, 0u8))?;
        let idx = reg.0 as usize;
        let base = match entry.bases.get(idx) {
            Some(&b) if idx < entry.num_bases as usize => b,
            _ => {
                return Err(ErrorKind::UnsupportedHardware
                    .at("register base index", hw_id, idx)
                    .want(entry.num_bases));
            }
        };
        base.checked_add(reg.1).ok_or(ErrorKind::InvalidArgument.at(
            "register base plus offset",
            base,
            reg.1,
        ))
    }

    pub const fn is_known_hwid(hw_id: u16) -> bool {
        matches!(
            hw_id,
            MP0_HWID
                | MP1_HWID
                | GC_HWID
                | MMHUB_HWID
                | ATHUB_HWID
                | NBIF_HWID
                | OSSSYS_HWID
                | HDP_HWID
                | DMU_HWID
                | SMUIO_HWID
                | THM_HWID
                | DF_HWID
                | PCIE_HWID
                | UMC_HWID
                | UVD_HWID
                | SDMA0_HWID
                | SDMA1_HWID
                | LSDMA_HWID
        )
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct GcTopology {
    pub num_shader_engines: u32,
    pub num_shader_arrays_per_se: u32,
    pub max_cu_per_sh: u32,
    pub num_cu_total: u32,
    pub num_rb_pipes: u32,
    pub wave_size: u32,
    pub lds_size_per_cu_bytes: u32,
    pub max_waves_per_simd: u32,
    pub num_simds_per_cu: u32,
    pub num_pipes: u32,
    pub num_queues_per_pipe: u32,
    pub gb_addr_config: u32,
    /// Texture coordinates truncate as the specs ask
    /// (`TA_CNTL2.TRUNCATE_COORD_MODE`), so samplers may always truncate.
    pub conformant_trunc_coord: bool,
    pub pad: [u8; 3],
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct IsaCaps {
    pub gfx_major: u8,
    pub gfx_minor: u8,
    pub wave32: bool,
    pub fp16: bool,
    pub int_dot_product: bool,
    pub wmma: bool,
}

impl IsaCaps {
    pub const fn from_gc_version(v: IpVersion) -> Self {
        let is_gfx12 = v.major == 12;
        Self {
            gfx_major: v.major,
            gfx_minor: v.minor,
            wave32: is_gfx12,
            fp16: is_gfx12,
            int_dot_product: is_gfx12,
            wmma: is_gfx12,
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct ScanoutReservation {
    pub fb_offset: u64,
    pub fb_size: u64,
    pub width: u32,
    pub height: u32,
    pub pitch_pixels: u32,
    pub active: bool,
    pub pipe_index: u8,
    pub pad: [u8; 2],
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct ClockRange {
    pub min_mhz: u16,
    pub max_mhz: u16,
}

#[derive(Debug, Clone, Copy, Default)]
#[repr(C)]
pub struct ClockCaps {
    pub gfxclk: ClockRange,
    pub uclk: ClockRange,
    pub fclk: ClockRange,
    pub socclk: ClockRange,
    pub dpm_features_enabled: u64,
}

/// Unified record of everything that varies by card. It crosses into other
/// processes as bytes, so no type in it has implicit padding: every byte is
/// a field, the same in 32-bit and 64-bit processes (checked below).
#[derive(Debug, Clone, Copy)]
#[repr(C)]
pub struct DeviceProps {
    pub vram_size_bytes: u64,
    pub visible_vram_bytes: u64,
    pub clocks: ClockCaps,
    pub scanout: ScanoutReservation,
    pub ips: IpTable,
    pub gc: GcTopology,
    pub psp_sos_version: u32,
    pub smu_version: u32,
    pub mes_sched_version: u32,
    pub mes_kiq_version: u32,
    pub vendor_id: u16,
    pub device_id: u16,
    pub revision_id: u8,
    pub isa: IsaCaps,
    pub pad: [u8; 5],
}

/// Each size is the sum of its fields, so none has room for padding.
const _: () = {
    use core::mem::size_of;
    assert!(size_of::<IpVersion>() == 3);
    assert!(size_of::<IpEntry>() == 2 + 1 + 3 + 1 + 1 + 4 * MAX_BASE_SEGMENTS);
    assert!(size_of::<IpTable>() == size_of::<IpEntry>() * MAX_IP_ENTRIES + 4);
    assert!(size_of::<GcTopology>() == 12 * 4 + 1 + 3);
    assert!(size_of::<IsaCaps>() == 6);
    assert!(size_of::<ScanoutReservation>() == 8 + 8 + 3 * 4 + 1 + 1 + 2);
    assert!(size_of::<ClockRange>() == 2 + 2);
    assert!(size_of::<ClockCaps>() == 4 * size_of::<ClockRange>() + 8);
    assert!(
        size_of::<DeviceProps>()
            == 8 + 8
                + size_of::<ClockCaps>()
                + size_of::<ScanoutReservation>()
                + size_of::<IpTable>()
                + size_of::<GcTopology>()
                + 4 * 4
                + 2
                + 2
                + 1
                + size_of::<IsaCaps>()
                + 5
    );
};

impl Default for DeviceProps {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceProps {
    pub const fn new() -> Self {
        Self {
            vendor_id: 0,
            device_id: 0,
            revision_id: 0,
            vram_size_bytes: 0,
            visible_vram_bytes: 0,
            ips: IpTable::new(),
            gc: GcTopology {
                num_shader_engines: 0,
                num_shader_arrays_per_se: 0,
                max_cu_per_sh: 0,
                num_cu_total: 0,
                num_rb_pipes: 0,
                wave_size: 32,
                lds_size_per_cu_bytes: 65536,
                max_waves_per_simd: 16,
                num_simds_per_cu: 2,
                num_pipes: 0,
                num_queues_per_pipe: 0,
                gb_addr_config: 0,
                conformant_trunc_coord: false,
                pad: [0; 3],
            },
            isa: IsaCaps {
                gfx_major: 0,
                gfx_minor: 0,
                wave32: false,
                fp16: false,
                int_dot_product: false,
                wmma: false,
            },
            scanout: ScanoutReservation {
                fb_offset: 0,
                fb_size: 0,
                width: 0,
                height: 0,
                pitch_pixels: 0,
                active: false,
                pipe_index: 0,
                pad: [0; 2],
            },
            clocks: ClockCaps {
                gfxclk: ClockRange {
                    min_mhz: 0,
                    max_mhz: 0,
                },
                uclk: ClockRange {
                    min_mhz: 0,
                    max_mhz: 0,
                },
                fclk: ClockRange {
                    min_mhz: 0,
                    max_mhz: 0,
                },
                socclk: ClockRange {
                    min_mhz: 0,
                    max_mhz: 0,
                },
                dpm_features_enabled: 0,
            },
            psp_sos_version: 0,
            smu_version: 0,
            mes_sched_version: 0,
            mes_kiq_version: 0,
            pad: [0; 5],
        }
    }
}
