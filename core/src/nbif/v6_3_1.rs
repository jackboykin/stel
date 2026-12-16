use super::super::discovery_defs::NBIF_HWID;
use super::super::error::{Error, ErrorKind};
use super::super::platform::{Platform, field_get, field_set, flush_mmio_read, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::RegAt;
use super::v6_3_1_regs::{
    AMDGPU_NAVI10_DOORBELL_IH, AMDGPU_NAVI10_DOORBELL64_VCN0_1,
    BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH,
    BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW, BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL,
    BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_EN,
    BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_MODE,
    BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_SIZE,
    BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL, BIF_BX_PF0_RSMU_DATA, BIF_BX_PF0_RSMU_INDEX,
    BIF_BX0_BIF_DOORBELL_INT_CNTL, BIF_BX0_BIF_DOORBELL_INT_CNTL_DOORBELL_INTERRUPT_DISABLE,
    BIF_BX0_BIF_FB_EN, BIF_BX0_BIF_FB_EN_FB_READ_EN, BIF_BX0_BIF_FB_EN_FB_WRITE_EN,
    BIF_BX0_INTERRUPT_CNTL, BIF_BX0_INTERRUPT_CNTL_IH_DUMMY_RD_OVERRIDE,
    BIF_BX0_INTERRUPT_CNTL_IH_REQ_NONSNOOP_EN, BIF_BX0_INTERRUPT_CNTL2,
    BIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL, BIF_BX0_REMAP_HDP_REG_FLUSH_CNTL,
    GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL,
    GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWADDR_31_28_VALUE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWID,
    GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_ENABLE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWADDR_31_28_VALUE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWID,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_ENABLE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_OFFSET,
    GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_SIZE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL,
    GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWADDR_31_28_VALUE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWID,
    GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_ENABLE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWADDR_31_28_VALUE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWID,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_ENABLE,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_OFFSET,
    GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_SIZE,
    KFD_MMIO_REMAP_HDP_REG_FLUSH_CNTL, RCC_DEV0_EPF0_RCC_DOORBELL_APER_EN,
    RCC_STRAP0_RCC_DEV0_EPF0_STRAP0, RCC_STRAP0_RCC_DEV0_EPF0_STRAP0_STRAP_ATI_REV_ID_DEV0_F0,
    REGS_ROM_OFFSET_CTRL, REGS_ROM_OFFSET_CTRL_ROM_OFFSET,
};

const PCI_COMMAND: u16 = 0x04;
const PCI_COMMAND_MEMORY: u16 = 0x0002;
const PCI_COMMAND_MASTER: u16 = 0x0004;
const PCI_CAP_LIST: u16 = 0x34;
const PCI_CAP_ID_EXP: u8 = 0x10;
const PCI_EXP_LNKCTL: u16 = 0x10;
const PCI_EXP_LNKCTL_ASPM_L1: u16 = 0x0002;

// Exact GC S2A port control words from Linux v7.3 `nbif_v6_3_1.c:306-307`
// (`0x3000_0007` and `0x3000_000d`), constructed from extracted sh_mask fields.
const NBIF_GC_S2A_PORT0_CTRL: u32 = field_set(
    field_set(
        field_set(
            0,
            GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWADDR_31_28_VALUE,
            3,
        ),
        GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_AWID,
        3,
    ),
    GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL_S2A_DOORBELL_PORT0_ENABLE,
    1,
);
const NBIF_GC_S2A_PORT3_CTRL: u32 = field_set(
    field_set(
        field_set(
            0,
            GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWADDR_31_28_VALUE,
            3,
        ),
        GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_AWID,
        6,
    ),
    GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL_S2A_DOORBELL_PORT3_ENABLE,
    1,
);

pub(crate) fn init<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    enable_pci_memory_and_master(p)?;
    disable_aspm_l1(p)?;

    let fb_en_reg = ips.reg_offset(NBIF_HWID, BIF_BX0_BIF_FB_EN)?;
    let mut fb_en = rreg32(p, fb_en_reg);
    fb_en = field_set(fb_en, BIF_BX0_BIF_FB_EN_FB_READ_EN, 1);
    fb_en = field_set(fb_en, BIF_BX0_BIF_FB_EN_FB_WRITE_EN, 1);
    wreg32(p, fb_en_reg, fb_en);

    // Remap HDP memory/register coherency flush registers (`nbif_v6_3_1.c:105-108`).
    let mem_flush_byte = ips
        .reg_offset(NBIF_HWID, BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL)?
        .dword()
        << 2;
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, BIF_BX0_REMAP_HDP_MEM_FLUSH_CNTL)?,
        mem_flush_byte,
    );
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, BIF_BX0_REMAP_HDP_REG_FLUSH_CNTL)?,
        mem_flush_byte + KFD_MMIO_REMAP_HDP_REG_FLUSH_CNTL,
    );

    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, RCC_DEV0_EPF0_RCC_DOORBELL_APER_EN)?,
        1,
    );
    init_selfring_aperture(p, ips)?;
    init_s2a_doorbell_ports(p, ips)
}

fn init_selfring_aperture<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let db_base = p.doorbell_bar_addr();
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_LOW)?,
        db_base as u32,
    );
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_BASE_HIGH)?,
        (db_base >> 32) as u32,
    );
    let self_cntl = ips.reg_offset(NBIF_HWID, BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL)?;
    let mut cntl = rreg32(p, self_cntl);
    cntl = field_set(
        cntl,
        BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_EN,
        1,
    );
    cntl = field_set(
        cntl,
        BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_MODE,
        1,
    );
    cntl = field_set(
        cntl,
        BIF_BX_PF0_DOORBELL_SELFRING_GPA_APER_CNTL_DOORBELL_SELFRING_GPA_APER_SIZE,
        0,
    );
    wreg32(p, self_cntl, cntl);
    Ok(())
}

fn init_s2a_doorbell_ports<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    // GC owns S2A ports 0 and 3 (`nbif_v6_3_1.c:306-307`).
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, GDC_S2A0_S2A_DOORBELL_ENTRY_0_CTRL)?,
        NBIF_GC_S2A_PORT0_CTRL,
    );
    wreg32(
        p,
        ips.reg_offset(NBIF_HWID, GDC_S2A0_S2A_DOORBELL_ENTRY_3_CTRL)?,
        NBIF_GC_S2A_PORT3_CTRL,
    );

    // IH owns S2A port 1 (`nbif_v6_3_1.c:341-379`).
    let s2a_1 = ips.reg_offset(NBIF_HWID, GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL)?;
    let mut port1 = rreg32(p, s2a_1);
    port1 = field_set(
        port1,
        GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_ENABLE,
        1,
    );
    port1 = field_set(
        port1,
        GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWID,
        0,
    );
    port1 = field_set(
        port1,
        GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_OFFSET,
        AMDGPU_NAVI10_DOORBELL_IH << 1,
    );
    port1 = field_set(
        port1,
        GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_RANGE_SIZE,
        2,
    );
    port1 = field_set(
        port1,
        GDC_S2A0_S2A_DOORBELL_ENTRY_1_CTRL_S2A_DOORBELL_PORT1_AWADDR_31_28_VALUE,
        0,
    );
    wreg32(p, s2a_1, port1);
    Ok(())
}

pub(crate) const VCN_DOORBELLS: u32 = AMDGPU_NAVI10_DOORBELL64_VCN0_1 << 1;

pub(crate) fn route_vcn_doorbells<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let s2a_4 = ips.reg_offset(NBIF_HWID, GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL)?;
    let mut port4 = rreg32(p, s2a_4);
    for (field, value) in [
        (
            GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_ENABLE,
            1,
        ),
        (
            GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWID,
            4,
        ),
        (
            GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_OFFSET,
            VCN_DOORBELLS,
        ),
        (
            GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_RANGE_SIZE,
            8,
        ),
        (
            GDC_S2A0_S2A_DOORBELL_ENTRY_4_CTRL_S2A_DOORBELL_PORT4_AWADDR_31_28_VALUE,
            4,
        ),
    ] {
        port4 = field_set(port4, field, value);
    }
    wreg32(p, s2a_4, port4);
    flush_mmio_read(p, s2a_4);
    Ok(())
}

/// Configure NBIF interrupt control registers for IH ring delivery (`nbif_v6_3_1.c:390-416`).
///
/// `dummy_page_dma_addr` must be a valid non-zero IOMMU-mapped 4 KiB DMA page
/// so non-MSI dummy PCIe reads never target bus address 0.
pub(crate) fn init_ih_control<P: Platform>(
    p: &P,
    ips: &IpTable,
    dummy_page_dma_addr: u64,
) -> Result<(), Error> {
    if dummy_page_dma_addr == 0 {
        return Err(ErrorKind::InvalidArgument.at("ih dummy page dma address", 0u8, 0u8));
    }
    let intr_cntl = ips.reg_offset(NBIF_HWID, BIF_BX0_INTERRUPT_CNTL)?;
    let intr_cntl2 = ips.reg_offset(NBIF_HWID, BIF_BX0_INTERRUPT_CNTL2)?;
    let db_int_cntl = ips.reg_offset(NBIF_HWID, BIF_BX0_BIF_DOORBELL_INT_CNTL)?;

    wreg32(p, intr_cntl2, (dummy_page_dma_addr >> 8) as u32);

    let mut cntl = rreg32(p, intr_cntl);
    cntl = field_set(cntl, BIF_BX0_INTERRUPT_CNTL_IH_DUMMY_RD_OVERRIDE, 0);
    // Match `nbif_v6_3_1.c:406-407`: always keep IH_REQ_NONSNOOP_EN = 0.
    cntl = field_set(cntl, BIF_BX0_INTERRUPT_CNTL_IH_REQ_NONSNOOP_EN, 0);
    wreg32(p, intr_cntl, cntl);

    let db_cntl = field_set(
        rreg32(p, db_int_cntl),
        BIF_BX0_BIF_DOORBELL_INT_CNTL_DOORBELL_INTERRUPT_DISABLE,
        0,
    );
    wreg32(p, db_int_cntl, db_cntl);
    Ok(())
}

/// Read the ASIC silicon revision strap (`nbif_v6_3_1.c:113-125`).
pub(crate) fn read_rev_id<P: Platform>(p: &P, ips: &IpTable) -> Result<u8, Error> {
    let reg = ips.reg_offset(NBIF_HWID, RCC_STRAP0_RCC_DEV0_EPF0_STRAP0)?;
    let val = rreg32(p, reg);
    Ok(field_get(
        val,
        RCC_STRAP0_RCC_DEV0_EPF0_STRAP0_STRAP_ATI_REV_ID_DEV0_F0,
    ) as u8)
}

/// Where the card's rom holds the vbios, in bytes: the register counts it in
/// 128 KiB.
pub(crate) fn vbios_rom_offset<P: Platform>(p: &P, ips: &IpTable) -> Result<u32, Error> {
    let reg = ips.reg_offset(NBIF_HWID, REGS_ROM_OFFSET_CTRL)?;
    let byte = reg
        .dword()
        .checked_mul(4)
        .ok_or(ErrorKind::UnsupportedHardware.at("register's byte address", NBIF_HWID, reg))?;
    let ctrl = rreg32_smn(p, ips, byte)?;
    Ok(field_get(ctrl, REGS_ROM_OFFSET_CTRL_ROM_OFFSET) << 17)
}

/// Read a 32-bit SMN register via NBIF `RSMU_INDEX`/`RSMU_DATA`
/// (`nbif_v6_3_1.c:449-463`, `amdgpu_reg_access.c:597-606`).
pub(crate) fn rreg32_smn<P: Platform>(p: &P, ips: &IpTable, smn_addr: u32) -> Result<u32, Error> {
    let idx = ips.reg_offset(NBIF_HWID, BIF_BX_PF0_RSMU_INDEX)?;
    let data = ips.reg_offset(NBIF_HWID, BIF_BX_PF0_RSMU_DATA)?;
    wreg32(p, idx, smn_addr);
    flush_mmio_read(p, idx);
    Ok(rreg32(p, data))
}

/// The register that flushes the host data path, found once: what is
/// settled when the card comes up is not looked up again at each use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hdp(RegAt);

impl Hdp {
    pub(crate) fn find(ips: &IpTable) -> Result<Self, Error> {
        ips.reg_offset(NBIF_HWID, BIF_BX_PF0_HDP_MEM_COHERENCY_FLUSH_CNTL)
            .map(Self)
    }

    /// Make what the cpu wrote to vram the gpu's to read. The
    /// write-combining buffers drain into the host data path first, then
    /// the path is flushed: amdgpu's order (`mb()` then
    /// `amdgpu_device_flush_hdp`, `amdgpu_gart.c:499-501`). Flushed first,
    /// the path would be flushed of bytes that had not reached it.
    pub(crate) fn flush<P: Platform>(self, p: &P) {
        p.write_barrier();
        wreg32(p, self.0, 0);
        flush_mmio_read(p, self.0);
    }
}

/// Flush the host data path while the card is still coming up.
pub(crate) fn flush_hdp<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    Hdp::find(ips)?.flush(p);
    Ok(())
}

/// Clear PCI Bus Master before issuing a mode1 reset so no rogue DMA lands mid-reset.
pub(crate) fn set_bus_master<P: Platform>(p: &P, enable: bool) -> Result<(), Error> {
    let cmd = p.pci_read_u16(PCI_COMMAND)?;
    let next = if enable {
        cmd | PCI_COMMAND_MASTER | PCI_COMMAND_MEMORY
    } else {
        cmd & !PCI_COMMAND_MASTER
    };
    p.pci_write_u16(PCI_COMMAND, next)
}

fn enable_pci_memory_and_master<P: Platform>(p: &P) -> Result<(), Error> {
    let cmd = p.pci_read_u16(PCI_COMMAND)?;
    let want = cmd | PCI_COMMAND_MEMORY | PCI_COMMAND_MASTER;
    if cmd != want {
        p.pci_write_u16(PCI_COMMAND, want)?;
    }
    Ok(())
}

fn disable_aspm_l1<P: Platform>(p: &P) -> Result<(), Error> {
    let mut cap = p.pci_read_u16(PCI_CAP_LIST)? & 0xfc;
    for _ in 0..48 {
        if cap == 0 {
            return Ok(());
        }
        let hdr = p.pci_read_u16(cap)?;
        let id = (hdr & 0xff) as u8;
        if id == PCI_CAP_ID_EXP {
            let lnkctl_off = cap + PCI_EXP_LNKCTL;
            let lnkctl = p.pci_read_u16(lnkctl_off)?;
            if lnkctl & PCI_EXP_LNKCTL_ASPM_L1 != 0 {
                p.pci_write_u16(lnkctl_off, lnkctl & !PCI_EXP_LNKCTL_ASPM_L1)?;
            }
            return Ok(());
        }
        cap = (hdr >> 8) & 0xfc;
    }
    Ok(())
}
