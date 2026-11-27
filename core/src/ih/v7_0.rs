use super::super::discovery_defs::OSSSYS_HWID;
use super::super::error::Error;
use super::super::gmc::v12_0::GmcConfig;
use super::super::mem::{BlockAllocator, PAGE_SIZE, PageCarver};
use super::super::nbif::v6_3_1_regs::AMDGPU_NAVI10_DOORBELL_IH;
use super::super::platform::{Platform, field_get, field_set, ring_doorbell, rreg32, wreg32};
use super::super::props::IpTable;
use super::super::reg::RegAt;
use super::v7_0_regs::{
    GFX_12_0_0__SRCID__UTCL2_FAULT, IH_DOORBELL_RPTR, IH_DOORBELL_RPTR_ENABLE,
    IH_DOORBELL_RPTR_OFFSET, IH_INT_FLOOD_CNTL, IH_INT_FLOOD_CNTL_FLOOD_CNTL_ENABLE, IH_RB_BASE,
    IH_RB_BASE_HI, IH_RB_CNTL, IH_RB_CNTL_ENABLE_INTR, IH_RB_CNTL_MC_RO, IH_RB_CNTL_MC_SNOOP,
    IH_RB_CNTL_MC_SPACE, IH_RB_CNTL_MC_VMID, IH_RB_CNTL_RB_ENABLE, IH_RB_CNTL_RB_SIZE,
    IH_RB_CNTL_RPTR_REARM, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, IH_RB_CNTL_WPTR_OVERFLOW_ENABLE,
    IH_RB_CNTL_WPTR_WRITEBACK_ENABLE, IH_RB_RPTR, IH_RB_WPTR, IH_RB_WPTR_ADDR_HI,
    IH_RB_WPTR_ADDR_LO, IH_RB_WPTR_RB_OVERFLOW, IH_STORM_CLIENT_LIST_CNTL,
    IH_STORM_CLIENT_LIST_CNTL_CLIENT18_IS_STORM_CLIENT, SOC21_IH_CLIENTID_GFX,
};

/// 4 KiB IH ring holds 128 32-byte IV entries (`RB_SIZE = log2(4096/4) = 10`).
pub const IH_RING_BYTES: usize = PAGE_SIZE as usize;
const IH_RING_SIZE_LOG2_DW: u32 = 10;
const IV_ENTRY_BYTES: u32 = 32;
pub const IH_RING_ENTRIES: usize = IH_RING_BYTES / IV_ENTRY_BYTES as usize;
/// An entry's offset in the ring. It drops the wptr's flag bits, so the read
/// pointer always meets the write pointer.
const ENTRY_MASK: u32 = (IH_RING_BYTES as u32 - 1) & !(IV_ENTRY_BYTES - 1);

/// Minimal non-blocking I/O trait for the interrupt half.
///
/// Intentionally exposes neither sleep nor DMA allocation.
pub trait IrqIo {
    fn mmio_read32(&self, at: RegAt) -> u32;
    fn mmio_write32(&self, at: RegAt, val: u32);
    fn vram_read32(&self, byte_offset: u64) -> Result<u32, Error>;
    /// Rings after a write barrier, as `ring_doorbell` does.
    fn doorbell_write64(&self, dword_index: u32, val: u64) -> Result<(), Error>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrqEvent {
    pub client_id: u8,
    pub src_id: u8,
    pub ring_id: u8,
    pub vmid: u8,
    pub pasid: u16,
    pub src_data: [u32; 4],
}

impl IrqEvent {
    pub const fn is_gfx_vm_fault(&self) -> bool {
        self.client_id == SOC21_IH_CLIENTID_GFX && self.src_id == GFX_12_0_0__SRCID__UTCL2_FAULT
    }

    /// Bits 12 to 43 of the address are the first source data word, 44 to 47
    /// the low nibble of the second (`gmc_v12_0_process_interrupt`).
    pub const fn fault_va(&self) -> u64 {
        (self.src_data[0] as u64) << 12 | ((self.src_data[1] & 0xf) as u64) << 44
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drained {
    pub events: usize,
    /// The ring overflowed and entries were overwritten before being read,
    /// so anyone waiting on an interrupt must look for themselves.
    pub lost: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct IrqHandler {
    ring_vram_offset: u64,
    wptr_vram_offset: u64,
    rptr: u32,
    doorbell_dword: u32,
    reg_ih_rb_cntl: RegAt,
    reg_ih_rb_rptr: RegAt,
    reg_ih_rb_wptr: RegAt,
}

impl IrqHandler {
    pub fn poll<I: IrqIo>(&mut self, io: &I, out: &mut [IrqEvent]) -> Result<Drained, Error> {
        let mut wptr = io
            .vram_read32(self.wptr_vram_offset)
            .unwrap_or_else(|_| io.mmio_read32(self.reg_ih_rb_wptr));
        let mut lost = false;
        if field_get(wptr, IH_RB_WPTR_RB_OVERFLOW) != 0 {
            // The written-back copy keeps a cleared overflow until the next
            // write, so the register decides (`ih_v7_0_get_wptr`).
            wptr = io.mmio_read32(self.reg_ih_rb_wptr);
            if field_get(wptr, IH_RB_WPTR_RB_OVERFLOW) != 0 {
                lost = true;
                // The oldest entry not overwritten follows the write pointer.
                self.rptr = (wptr + IV_ENTRY_BYTES) & ENTRY_MASK;
                let cntl = io.mmio_read32(self.reg_ih_rb_cntl);
                io.mmio_write32(
                    self.reg_ih_rb_cntl,
                    field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 1),
                );
                io.mmio_write32(
                    self.reg_ih_rb_cntl,
                    field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 0),
                );
            }
        }
        let wptr = wptr & ENTRY_MASK;
        let mut count = 0usize;

        while self.rptr != wptr && count < out.len() {
            let entry_off = self.ring_vram_offset + (self.rptr as u64);
            let dw0 = io.vram_read32(entry_off)?;
            let dw3 = io.vram_read32(entry_off + 12)?;
            let d0 = io.vram_read32(entry_off + 16)?;
            let d1 = io.vram_read32(entry_off + 20)?;
            let d2 = io.vram_read32(entry_off + 24)?;
            let d3 = io.vram_read32(entry_off + 28)?;

            out[count] = IrqEvent {
                client_id: (dw0 & 0xff) as u8,
                src_id: ((dw0 >> 8) & 0xff) as u8,
                ring_id: ((dw0 >> 16) & 0xff) as u8,
                vmid: ((dw0 >> 24) & 0x0f) as u8,
                pasid: (dw3 & 0xffff) as u16,
                src_data: [d0, d1, d2, d3],
            };
            count += 1;
            self.rptr = (self.rptr + IV_ENTRY_BYTES) & ENTRY_MASK;
        }

        if count > 0 || lost {
            io.doorbell_write64(self.doorbell_dword, self.rptr as u64)?;
            io.mmio_write32(self.reg_ih_rb_rptr, self.rptr);
        }
        Ok(Drained {
            events: count,
            lost,
        })
    }

    pub const fn ring_vram_offset(&self) -> u64 {
        self.ring_vram_offset
    }

    pub const fn wptr_vram_offset(&self) -> u64 {
        self.wptr_vram_offset
    }
}

pub fn init<P: Platform>(
    p: &P,
    ips: &IpTable,
    gmc: &GmcConfig,
    vram: &mut BlockAllocator,
    carver: &mut PageCarver,
) -> Result<IrqHandler, Error> {
    let ring_off = carver.alloc_page(vram)?;
    let wptr_off = match carver.alloc_page(vram) {
        Ok(o) => o,
        Err(e) => {
            carver.free_pages(vram, ring_off, 1);
            return Err(e);
        }
    };
    p.vram_zero(ring_off, IH_RING_BYTES)?;
    p.vram_zero(wptr_off, PAGE_SIZE as usize)?;

    let reg_cntl = ips.reg_offset(OSSSYS_HWID, IH_RB_CNTL)?;
    let reg_rptr = ips.reg_offset(OSSSYS_HWID, IH_RB_RPTR)?;
    let reg_wptr = ips.reg_offset(OSSSYS_HWID, IH_RB_WPTR)?;

    let mut cntl = rreg32(p, reg_cntl);
    cntl = field_set(cntl, IH_RB_CNTL_RB_ENABLE, 0);
    cntl = field_set(cntl, IH_RB_CNTL_ENABLE_INTR, 0);
    cntl = field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 0);
    wreg32(p, reg_cntl, cntl);

    let ring_mc = gmc.vram_to_mc(ring_off);
    let wptr_mc = gmc.vram_to_mc(wptr_off);
    let doorbell_dword = AMDGPU_NAVI10_DOORBELL_IH << 1;
    program_ih_ring_regs(p, ips, ring_mc, wptr_mc, doorbell_dword)?;

    // Enable ring with writeback into VRAM (MC_SPACE = 4 -> VRAM/FB).
    cntl = field_set(cntl, IH_RB_CNTL_RB_SIZE, IH_RING_SIZE_LOG2_DW);
    cntl = field_set(cntl, IH_RB_CNTL_WPTR_WRITEBACK_ENABLE, 1);
    cntl = field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_ENABLE, 1);
    cntl = field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 1);
    cntl = field_set(cntl, IH_RB_CNTL_MC_SPACE, 4);
    cntl = field_set(cntl, IH_RB_CNTL_MC_SNOOP, 0);
    cntl = field_set(cntl, IH_RB_CNTL_MC_RO, 0);
    cntl = field_set(cntl, IH_RB_CNTL_MC_VMID, 0);
    cntl = field_set(cntl, IH_RB_CNTL_RB_ENABLE, 1);
    cntl = field_set(cntl, IH_RB_CNTL_ENABLE_INTR, 1);
    // A read-pointer write that leaves entries behind raises the msi again,
    // so a handler may stop after a bounded drain. A polling host never sees it.
    cntl = field_set(cntl, IH_RB_CNTL_RPTR_REARM, 1);
    wreg32(p, reg_cntl, cntl);
    // The overflow flag clears as `WPTR_OVERFLOW_CLEAR` goes from 0 to 1,
    // and while it stays 1 no overflow is flagged: on the card a reader
    // lapped twice over saw no flag (`ih_v6_0.c` clears it; `ih_v7_0.c`
    // leaves it set).
    wreg32(
        p,
        reg_cntl,
        field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 0),
    );

    Ok(IrqHandler {
        ring_vram_offset: ring_off,
        wptr_vram_offset: wptr_off,
        rptr: 0,
        doorbell_dword,
        reg_ih_rb_cntl: reg_cntl,
        reg_ih_rb_rptr: reg_rptr,
        reg_ih_rb_wptr: reg_wptr,
    })
}

fn program_ih_ring_regs<P: Platform>(
    p: &P,
    ips: &IpTable,
    ring_mc: u64,
    wptr_mc: u64,
    doorbell_dword: u32,
) -> Result<(), Error> {
    wreg32(
        p,
        ips.reg_offset(OSSSYS_HWID, IH_RB_BASE)?,
        (ring_mc >> 8) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(OSSSYS_HWID, IH_RB_BASE_HI)?,
        ((ring_mc >> 40) & 0xff) as u32,
    );
    wreg32(
        p,
        ips.reg_offset(OSSSYS_HWID, IH_RB_WPTR_ADDR_LO)?,
        wptr_mc as u32,
    );
    wreg32(
        p,
        ips.reg_offset(OSSSYS_HWID, IH_RB_WPTR_ADDR_HI)?,
        ((wptr_mc >> 32) & 0xffff) as u32,
    );
    wreg32(p, ips.reg_offset(OSSSYS_HWID, IH_RB_RPTR)?, 0);
    wreg32(p, ips.reg_offset(OSSSYS_HWID, IH_RB_WPTR)?, 0);

    let mut db = 0u32;
    db = field_set(db, IH_DOORBELL_RPTR_OFFSET, doorbell_dword);
    db = field_set(db, IH_DOORBELL_RPTR_ENABLE, 1);
    wreg32(p, ips.reg_offset(OSSSYS_HWID, IH_DOORBELL_RPTR)?, db);

    // Enable storm/flood control matching `ih_v7_0.c:353-360`.
    let storm_reg = ips.reg_offset(OSSSYS_HWID, IH_STORM_CLIENT_LIST_CNTL)?;
    wreg32(
        p,
        storm_reg,
        field_set(
            rreg32(p, storm_reg),
            IH_STORM_CLIENT_LIST_CNTL_CLIENT18_IS_STORM_CLIENT,
            1,
        ),
    );
    let flood_reg = ips.reg_offset(OSSSYS_HWID, IH_INT_FLOOD_CNTL)?;
    wreg32(
        p,
        flood_reg,
        field_set(rreg32(p, flood_reg), IH_INT_FLOOD_CNTL_FLOOD_CNTL_ENABLE, 1),
    );
    Ok(())
}

pub fn disable<P: Platform>(p: &P, ips: &IpTable) -> Result<(), Error> {
    let reg_cntl = ips.reg_offset(OSSSYS_HWID, IH_RB_CNTL)?;
    let mut cntl = rreg32(p, reg_cntl);
    cntl = field_set(cntl, IH_RB_CNTL_RB_ENABLE, 0);
    cntl = field_set(cntl, IH_RB_CNTL_ENABLE_INTR, 0);
    cntl = field_set(cntl, IH_RB_CNTL_WPTR_OVERFLOW_CLEAR, 0);
    wreg32(p, reg_cntl, cntl);
    Ok(())
}

pub struct PlatformIrqIo<'a, P: Platform>(pub &'a P);

impl<P: Platform> IrqIo for PlatformIrqIo<'_, P> {
    fn mmio_read32(&self, at: RegAt) -> u32 {
        rreg32(self.0, at)
    }

    fn mmio_write32(&self, at: RegAt, val: u32) {
        wreg32(self.0, at, val);
    }

    fn vram_read32(&self, byte_offset: u64) -> Result<u32, Error> {
        self.0.vram_read32(byte_offset)
    }

    fn doorbell_write64(&self, dword_index: u32, val: u64) -> Result<(), Error> {
        ring_doorbell(self.0, dword_index, val)
    }
}
