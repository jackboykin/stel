use super::discovery_defs::{
    BINARY_HDR_BINARY_CHECKSUM, BINARY_HDR_BINARY_SIGNATURE, BINARY_HDR_BINARY_SIZE,
    BINARY_HDR_TABLE_LIST, BINARY_HDR_V2_TABLE_LIST, BINARY_HDR_VERSION_MAJOR, BINARY_SIGNATURE,
    DIE_HDR_DIE_ID, DIE_HDR_NUM_IPS, DIE_HDR_SIZE, DIE_INFO_DIE_OFFSET, DIE_INFO_SIZE,
    DISCOVERY_TABLE_SIGNATURE, DISCOVERY_TMR_OFFSET, DISCOVERY_TMR_SIZE, GC, GC_HWID,
    GC_INFO_V1_LDS_SIZE, GC_INFO_V1_MAX_WAVES_PER_SIMD, GC_INFO_V1_NUM_RB_PER_SE,
    GC_INFO_V1_NUM_SA_PER_SE, GC_INFO_V1_NUM_SE, GC_INFO_V1_NUM_WGP0_PER_SA,
    GC_INFO_V1_NUM_WGP1_PER_SA, GC_INFO_V1_SIZE, GC_INFO_V1_WAVE_SIZE, GC_INFO_V2_LDS_SIZE,
    GC_INFO_V2_MAX_WAVES_PER_SIMD, GC_INFO_V2_NUM_CU_PER_SH, GC_INFO_V2_NUM_RB_PER_SE,
    GC_INFO_V2_NUM_SE, GC_INFO_V2_NUM_SH_PER_SE, GC_INFO_V2_SIZE, GC_INFO_V2_WAVE_SIZE,
    GC_TABLE_ID, GPU_INFO_HDR_TABLE_ID, GPU_INFO_HDR_TABLE_SIZE, GPU_INFO_HDR_VERSION_MAJOR,
    IP_DISCOVERY, IP_DISCOVERY_HDR_BASE_ADDR_64_BIT, IP_DISCOVERY_HDR_BASE_ADDR_64_BIT_WORD,
    IP_DISCOVERY_HDR_DIE_INFO, IP_DISCOVERY_HDR_FLAGS, IP_DISCOVERY_HDR_NUM_DIES,
    IP_DISCOVERY_HDR_SIGNATURE, IP_DISCOVERY_HDR_TABLE_SIZE, IP_V4_BASE_ADDRESS, IP_V4_HW_ID,
    IP_V4_INSTANCE_NUMBER, IP_V4_MAJOR, IP_V4_MINOR, IP_V4_NUM_BASE_ADDRESS, IP_V4_REVISION,
    MMMP0_SMN_C2PMSG_33, MMRCC_CONFIG_MEMSIZE, TABLE_INFO_CHECKSUM, TABLE_INFO_OFFSET,
    TABLE_INFO_SIZE,
};
use super::error::{Error, ErrorKind};
use super::le::Le;
use super::mem::VramBlock;
use super::platform::{LogLevel, Platform, rreg32};
use super::props::{
    DeviceProps, GcTopology, IpEntry, IpTable, IpVersion, IsaCaps, MAX_BASE_SEGMENTS,
};

const MAX_DIES: usize = (IP_DISCOVERY_HDR_FLAGS - IP_DISCOVERY_HDR_DIE_INFO) / DIE_INFO_SIZE;

/// Wait for IFWI init, read the discovery binary from VRAM into `buf`, and parse it.
///
/// `buf` must hold `DISCOVERY_TMR_SIZE` bytes; the caller backs it with its
/// staging buffer so no large array sits on the stack.
pub fn discover_device<P: Platform>(
    p: &P,
    buf: &mut [u8],
    props: &mut DeviceProps,
) -> Result<(), Error> {
    let id = p.pci_read_u32(0x00)?;
    props.vendor_id = id as u16;
    props.device_id = (id >> 16) as u16;
    props.revision_id = p.pci_read_u32(0x08)? as u8;
    if props.vendor_id != 0x1002 {
        return Err(ErrorKind::UnsupportedHardware
            .at("pci vendor id", 0u8, props.vendor_id)
            .want(0x1002u16));
    }

    // IFWI init normally finishes long before us; amdgpu waits up to 2 s and
    // reads on regardless (`amdgpu_discovery_get_tmr_info`).
    let mut ifwi = 0;
    for _ in 0..2000 {
        ifwi = rreg32(p, MMMP0_SMN_C2PMSG_33);
        if ifwi & 0x8000_0000 != 0 {
            break;
        }
        p.sleep_ms(1);
    }
    if ifwi & 0x8000_0000 == 0 {
        p.log(
            LogLevel::Warn,
            format_args!("discovery: ifwi not ready, MP0 C2PMSG_33 reads {ifwi:#x}"),
        );
    }

    let vram_mb = rreg32(p, MMRCC_CONFIG_MEMSIZE);
    if vram_mb == 0 || vram_mb == u32::MAX {
        return Err(ErrorKind::DiscoveryInvalid.at(
            "RCC_CONFIG_MEMSIZE in MiB",
            MMRCC_CONFIG_MEMSIZE,
            vram_mb,
        ));
    }
    let vram_bytes = (vram_mb as u64) << 20;
    if p.vram_size() < vram_bytes {
        return Err(ErrorKind::UnsupportedHardware
            .at("bar0 spans vram", 0u8, p.vram_size())
            .want(vram_bytes));
    }
    props.vram_size_bytes = vram_bytes;
    props.visible_vram_bytes = p.vram_size();

    let table_at = vram_bytes - DISCOVERY_TMR_OFFSET;
    let len = buf.len();
    let bin = buf.get_mut(..DISCOVERY_TMR_SIZE as usize).ok_or(
        ErrorKind::InvalidArgument
            .at("discovery buffer length", 0u8, len)
            .want(DISCOVERY_TMR_SIZE),
    )?;
    p.vram_read_bytes(VramBlock::holding(table_at).at(table_at), bin);
    parse_discovery_binary(bin, props)
}

#[inline(never)]
pub fn parse_discovery_binary(bin: &[u8], props: &mut DeviceProps) -> Result<(), Error> {
    let d = Le::new(bin, ErrorKind::DiscoveryInvalid);
    let sig = d.u32(BINARY_HDR_BINARY_SIGNATURE)?;
    if sig != BINARY_SIGNATURE {
        return Err(d
            .fail("binary signature", BINARY_HDR_BINARY_SIGNATURE, sig)
            .want(BINARY_SIGNATURE));
    }

    // The checksum covers the binary after its own field (`amdgpu_discovery_init`).
    let size = d.u16(BINARY_HDR_BINARY_SIZE)? as usize;
    let summed = BINARY_HDR_BINARY_CHECKSUM + 2;
    let body = d.bytes(summed, size.saturating_sub(summed))?;
    check_sum(body, summed, d.u16(BINARY_HDR_BINARY_CHECKSUM)?)?;

    let list = match d.u16(BINARY_HDR_VERSION_MAJOR)? {
        0 | 1 => BINARY_HDR_TABLE_LIST,
        2 => BINARY_HDR_V2_TABLE_LIST,
        v => return Err(d.fail("binary major version", BINARY_HDR_VERSION_MAJOR, v)),
    };

    let (ip_at, ip_sum) = table(&d, list, IP_DISCOVERY as usize)?;
    parse_ip_table(&d, ip_at, ip_sum, &mut props.ips)?;
    if let Some(v) = props.ips.version(GC_HWID, 0) {
        props.isa = IsaCaps::from_gc_version(v);
    }

    let (gc_at, gc_sum) = table(&d, list, GC as usize)?;
    if gc_at != 0 {
        parse_gc_info(&d, gc_at, gc_sum, &mut props.gc)?;
    }
    Ok(())
}

fn table(d: &Le<'_>, list: usize, id: usize) -> Result<(usize, u16), Error> {
    let info = list + id * TABLE_INFO_SIZE;
    Ok((
        d.u16(info + TABLE_INFO_OFFSET)? as usize,
        d.u16(info + TABLE_INFO_CHECKSUM)?,
    ))
}

fn check_sum(bytes: &[u8], at: usize, want: u16) -> Result<(), Error> {
    let sum = checksum16(bytes);
    if sum != want {
        return Err(ErrorKind::DiscoveryChecksum
            .at("byte sum of table", at, sum)
            .want(want));
    }
    Ok(())
}

#[inline(never)]
fn parse_ip_table(d: &Le<'_>, at: usize, sum: u16, ips: &mut IpTable) -> Result<(), Error> {
    let sig = d.u32(at + IP_DISCOVERY_HDR_SIGNATURE)?;
    if sig != DISCOVERY_TABLE_SIGNATURE {
        return Err(d
            .fail("ip discovery signature", at, sig)
            .want(DISCOVERY_TABLE_SIGNATURE));
    }
    let size = d.u16(at + IP_DISCOVERY_HDR_TABLE_SIZE)? as usize;
    check_sum(d.bytes(at, size)?, at, sum)?;

    let num_dies = d.u16(at + IP_DISCOVERY_HDR_NUM_DIES)? as usize;
    if num_dies > MAX_DIES {
        return Err(d
            .fail(
                "ip discovery die count",
                at + IP_DISCOVERY_HDR_NUM_DIES,
                num_dies,
            )
            .want(MAX_DIES));
    }
    let wide = d.u32(at + IP_DISCOVERY_HDR_BASE_ADDR_64_BIT_WORD)?
        & IP_DISCOVERY_HDR_BASE_ADDR_64_BIT.mask()
        != 0;

    ips.clear();
    for die in 0..num_dies {
        let info = at + IP_DISCOVERY_HDR_DIE_INFO + die * DIE_INFO_SIZE;
        let die_at = d.u16(info + DIE_INFO_DIE_OFFSET)? as usize;
        parse_die(d, die_at, die, wide, ips)?;
    }
    Ok(())
}

fn parse_die(
    d: &Le<'_>,
    at: usize,
    index: usize,
    wide: bool,
    ips: &mut IpTable,
) -> Result<(), Error> {
    let id = d.u16(at + DIE_HDR_DIE_ID)?;
    if id as usize != index {
        return Err(d.fail("die id", at + DIE_HDR_DIE_ID, id).want(index));
    }
    let base_width = if wide { 8 } else { 4 };
    let mut ip = at + DIE_HDR_SIZE;
    for _ in 0..d.u16(at + DIE_HDR_NUM_IPS)? {
        let num_bases = d.u8(ip + IP_V4_NUM_BASE_ADDRESS)? as usize;
        let mut entry = IpEntry {
            hw_id: d.u16(ip + IP_V4_HW_ID)?,
            instance: d.u8(ip + IP_V4_INSTANCE_NUMBER)?,
            version: IpVersion::new(
                d.u8(ip + IP_V4_MAJOR)?,
                d.u8(ip + IP_V4_MINOR)?,
                d.u8(ip + IP_V4_REVISION)?,
            ),
            num_bases: num_bases.min(MAX_BASE_SEGMENTS) as u8,
            pad: 0,
            bases: [0; MAX_BASE_SEGMENTS],
        };
        for (k, slot) in entry.bases.iter_mut().take(num_bases).enumerate() {
            let base = ip + IP_V4_BASE_ADDRESS + k * base_width;
            // A 64-bit base keeps its low 32 bits as a dword address; bits above
            // follow an asic format amdgpu discards (`amdgpu_discovery_reg_base_init`).
            *slot = if wide {
                d.u64(base)? as u32 & 0x3fff_ffff
            } else {
                d.u32(base)?
            };
        }
        if IpTable::is_known_hwid(entry.hw_id) && !ips.push(entry) {
            return Err(d.fail("ip blocks kept from discovery", ip, ips.entries().len()));
        }
        ip += IP_V4_BASE_ADDRESS + num_bases * base_width;
    }
    Ok(())
}

#[inline(never)]
fn parse_gc_info(d: &Le<'_>, at: usize, sum: u16, out: &mut GcTopology) -> Result<(), Error> {
    let id = d.u32(at + GPU_INFO_HDR_TABLE_ID)?;
    if id != GC_TABLE_ID {
        return Err(d.fail("gc table id", at, id).want(GC_TABLE_ID));
    }
    let size = d.u32(at + GPU_INFO_HDR_TABLE_SIZE)? as usize;
    check_sum(d.bytes(at, size)?, at, sum)?;

    let major = d.u16(at + GPU_INFO_HDR_VERSION_MAJOR)?;
    let need = match major {
        1 => GC_INFO_V1_SIZE,
        2 => GC_INFO_V2_SIZE,
        v => return Err(d.fail("gc table major version", at, v)),
    };
    if size < need {
        return Err(d.fail("gc table size", at, size).want(need));
    }
    let gc = Le::new(d.bytes(at, size)?, ErrorKind::DiscoveryInvalid);
    let f = |v1: usize, v2: usize| gc.u32(if major == 1 { v1 } else { v2 });

    let num_se = f(GC_INFO_V1_NUM_SE, GC_INFO_V2_NUM_SE)?;
    // v1 counts work-group processors of two compute units each.
    let (max_cu_per_sh, sa_per_se) = if major == 1 {
        let wgps =
            f(GC_INFO_V1_NUM_WGP0_PER_SA, 0)?.saturating_add(f(GC_INFO_V1_NUM_WGP1_PER_SA, 0)?);
        (wgps.saturating_mul(2), f(GC_INFO_V1_NUM_SA_PER_SE, 0)?)
    } else {
        (
            f(0, GC_INFO_V2_NUM_CU_PER_SH)?,
            f(0, GC_INFO_V2_NUM_SH_PER_SE)?,
        )
    };

    out.num_shader_engines = num_se;
    out.num_shader_arrays_per_se = sa_per_se;
    out.max_cu_per_sh = max_cu_per_sh;
    out.num_cu_total = num_se
        .saturating_mul(sa_per_se)
        .saturating_mul(max_cu_per_sh);
    out.num_rb_pipes =
        num_se.saturating_mul(f(GC_INFO_V1_NUM_RB_PER_SE, GC_INFO_V2_NUM_RB_PER_SE)?);
    out.wave_size = f(GC_INFO_V1_WAVE_SIZE, GC_INFO_V2_WAVE_SIZE)?;
    out.lds_size_per_cu_bytes = f(GC_INFO_V1_LDS_SIZE, GC_INFO_V2_LDS_SIZE)?.saturating_mul(1024);
    out.max_waves_per_simd = f(GC_INFO_V1_MAX_WAVES_PER_SIMD, GC_INFO_V2_MAX_WAVES_PER_SIMD)?;
    out.num_simds_per_cu = 2;
    out.num_pipes = 2;
    out.num_queues_per_pipe = 8;
    out.gb_addr_config = 0;
    out.conformant_trunc_coord = false;
    Ok(())
}

pub fn checksum16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0u16, |s, &b| s.wrapping_add(b as u16))
}
