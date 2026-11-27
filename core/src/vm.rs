use super::error::{Error, ErrorKind};
use super::gmc::v12_0::GmcConfig;
use super::mem::{BLOCK_SIZE, BlockAllocator, MAX_BLOCKS, PAGE_SIZE, PageCarver, VramBlock};
use super::platform::Platform;
use super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_EXECUTABLE, AMDGPU_PTE_IS_PTE, AMDGPU_PTE_READABLE,
    AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE, MTYPE_NC, MTYPE_UC,
};

/// Default base VA handed out to client allocations (4 GiB, leaving low addresses unmapped
/// so null-pointer GPU dereferences fault cleanly).
pub const USER_VA_BASE: u64 = 0x1_0000_0000;

pub const MAX_VM_PFN: u64 = 1u64 << 36;

const GFX12_MTYPE_SHIFT: u64 = 54;

/// The window an address space hands out va from, from `USER_VA_BASE`: as
/// many 2 MiB blocks as the block bitmap holds, twice this card's vram.
/// Every mapping is vram, so live va never exceeds it, and freed va is
/// reused, so the tables stay within the window's.
const VA_WINDOW_BLOCKS: usize = MAX_BLOCKS;

/// Page-table pages an address space can need: the root, the PDB1 pages
/// and the PDB0 pages (each 1 GiB of 2 MiB entries) the window spans, one
/// more of each where the window is not aligned to them.
const MAX_TRACKED_PT_PAGES: usize =
    1 + 2 + (VA_WINDOW_BLOCKS * BLOCK_SIZE as usize).div_ceil(1 << 30) + 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemType {
    Nc,
    Uc,
}

impl MemType {
    pub const fn pte_bits(self) -> u64 {
        let m = match self {
            Self::Nc => MTYPE_NC,
            Self::Uc => MTYPE_UC,
        };
        (m & 0x3) << GFX12_MTYPE_SHIFT
    }
}

/// GPU access permissions for a 4 KiB GFX12 PTE (`amdgpu_vm.h:65-68`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagePerms {
    Ro,
    Rx,
    Rw,
}

impl PagePerms {
    pub const fn pte_bits(self) -> u64 {
        match self {
            Self::Ro => AMDGPU_PTE_READABLE,
            Self::Rx => AMDGPU_PTE_READABLE | AMDGPU_PTE_EXECUTABLE,
            Self::Rw => AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE,
        }
    }
}

/// Process address space ids: 16 bits on the card, 0 meaning none. They are
/// handed out cyclically, as amdgpu does (`amdgpu_ids.c`), so a freed id comes
/// back as late as possible and a fault still in the interrupt ring cannot
/// name its next owner.
#[derive(Debug, Clone, Copy)]
pub struct PasidMap {
    used: [u64; 1024],
    last: u16,
}

impl PasidMap {
    pub const fn new() -> Self {
        let mut used = [0; 1024];
        used[0] = 1;
        Self { used, last: 0 }
    }

    pub fn alloc(&mut self) -> Result<u16, Error> {
        let start = (self.last as usize + 1) & 0xffff;
        let id = self
            .first_free(start, 1 << 16)
            .or_else(|| self.first_free(0, start))
            .ok_or(ErrorKind::PasidsExhausted.at("free pasids", 0u8, 0u8))?;
        self.used[id / 64] |= 1 << (id % 64);
        self.last = id as u16;
        Ok(id as u16)
    }

    pub fn free(&mut self, id: u16) {
        if id != 0 {
            self.used[id as usize / 64] &= !(1 << (id % 64));
        }
    }

    fn first_free(&self, lo: usize, hi: usize) -> Option<usize> {
        let mut i = lo;
        while i < hi {
            let free = !self.used[i / 64] & (!0u64 << (i % 64));
            if free != 0 {
                let id = i / 64 * 64 + free.trailing_zeros() as usize;
                return (id < hi).then_some(id);
            }
            i = (i / 64 + 1) * 64;
        }
        None
    }
}

impl Default for PasidMap {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct AddressSpace {
    pub pasid: u16,
    pub root_vram_offset: u64,
    pub proc_ctx_vram_offset: u64,
    gmc: GmcConfig,
    va: BlockAllocator,
    pt_pages: [u64; MAX_TRACKED_PT_PAGES],
    pt_count: usize,
    active_queues: u32,
    /// Something of this space could not be taken away from the gpu, which
    /// may still reach it. Nothing the space mapped is reused before the
    /// card is reset, and every later call on the space is refused.
    lost: bool,
}

impl AddressSpace {
    pub fn init<P: Platform>(
        p: &P,
        gmc: &GmcConfig,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        pasid: u16,
    ) -> Result<Self, Error> {
        let mut slot = core::mem::MaybeUninit::uninit();
        Self::init_in_place(&mut slot, p, gmc, vram, carver, pasid)?;
        // SAFETY: `init_in_place` initialized every field on `Ok(())`.
        Ok(unsafe { slot.assume_init() })
    }

    /// Initialize an address space directly in caller storage so its 2 KiB VA
    /// bitmap and page-table array never live on the stack.
    #[inline(never)]
    pub fn init_in_place<P: Platform>(
        slot: &mut core::mem::MaybeUninit<Self>,
        p: &P,
        gmc: &GmcConfig,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        pasid: u16,
    ) -> Result<(), Error> {
        let root_off = carver.alloc_page(vram)?;
        if let Err(e) = p.vram_zero(root_off, PAGE_SIZE as usize) {
            carver.free_pages(vram, root_off, 1);
            return Err(e);
        }

        let ctx_off = match carver.alloc_page(vram) {
            Ok(off) => off,
            Err(e) => {
                carver.free_pages(vram, root_off, 1);
                return Err(e);
            }
        };
        if let Err(e) = p.vram_zero(ctx_off, PAGE_SIZE as usize) {
            carver.free_pages(vram, ctx_off, 1);
            carver.free_pages(vram, root_off, 1);
            return Err(e);
        }

        let ptr = slot.as_mut_ptr();
        // SAFETY: `AddressSpace` consists of plain integer/array fields whose
        // all-zero bit pattern is valid, and every field is then set below.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            (&raw mut (*ptr).pasid).write(pasid);
            (&raw mut (*ptr).root_vram_offset).write(root_off);
            (&raw mut (*ptr).proc_ctx_vram_offset).write(ctx_off);
            (&raw mut (*ptr).gmc).write(*gmc);
            (*ptr).pt_pages[0] = root_off;
            (&raw mut (*ptr).pt_count).write(1);
            (&raw mut (*ptr).active_queues).write(0);
            if let Err(e) = (*ptr).va.init(VA_WINDOW_BLOCKS as u64 * BLOCK_SIZE) {
                carver.free_pages(vram, ctx_off, 1);
                carver.free_pages(vram, root_off, 1);
                return Err(e);
            }
        }
        Ok(())
    }

    #[inline]
    pub const fn has_active_queues(&self) -> bool {
        self.active_queues > 0
    }

    #[inline]
    pub const fn is_lost(&self) -> bool {
        self.lost
    }

    pub(super) fn mark_lost(&mut self) {
        self.lost = true;
    }

    /// Refuses a lost space.
    pub(super) fn usable(&self) -> Result<(), Error> {
        if self.lost {
            return Err(ErrorKind::Lost.at("address space of pasid", self.pasid, 0u8));
        }
        Ok(())
    }

    pub(super) fn note_queue_added(&mut self) {
        self.active_queues = self.active_queues.saturating_add(1);
    }

    pub(super) fn note_queue_removed(&mut self) {
        self.active_queues = self.active_queues.saturating_sub(1);
    }

    /// Root page directory address formatted for `VM_CONTEXT*_PAGE_TABLE_BASE_ADDR`
    /// and MES `ADD_QUEUE.page_table_base_addr` (`vram_to_phys(root) | AMDGPU_PTE_VALID`).
    #[inline]
    pub const fn root_pd_addr(&self) -> u64 {
        (self.gmc.vram_to_phys(self.root_vram_offset) & !0xfff) | AMDGPU_PTE_VALID
    }

    pub fn reserve_va(&mut self, num_blocks: usize) -> Result<u64, Error> {
        let full = || {
            ErrorKind::AddressSpaceFull
                .at("va blocks", 0u8, num_blocks)
                .want(VA_WINDOW_BLOCKS)
        };
        let count = u32::try_from(num_blocks).map_err(|_| full())?;
        let first = self.va.alloc_contiguous(count).map_err(|_| full())?;
        Ok(USER_VA_BASE + first.offset())
    }

    /// Give back `num_blocks` of address from `va` that were reserved and
    /// never mapped.
    pub(super) fn release_va(&mut self, va: u64, num_blocks: usize) {
        let Some(first) = va.checked_sub(USER_VA_BASE) else {
            return;
        };
        for i in 0..num_blocks as u64 {
            let block = (first / BLOCK_SIZE).wrapping_add(i);
            self.va.free_block(VramBlock(block as u32));
        }
    }

    pub fn map_blocks<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        va: u64,
        blocks: &[VramBlock],
        mtype: MemType,
    ) -> Result<(), Error> {
        check_block_span(va, blocks.len())?;
        for (i, &blk) in blocks.iter().enumerate() {
            let cur_va = va + (i as u64) * BLOCK_SIZE;
            self.map_one_block(p, vram, carver, cur_va, blk, mtype)?;
        }
        Ok(())
    }

    /// Attach a caller-populated 4 KiB PTB page at 2 MiB-aligned `va`'s PDB0
    /// slot (non-leaf PDE, `AMDGPU_PDE_PTE_GFX12` clear). The caller owns
    /// `ptb_vram_offset` and frees it only after `unmap_blocks` and a TLB flush.
    pub fn map_ptb<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        va: u64,
        ptb_vram_offset: u64,
    ) -> Result<(), Error> {
        check_block_span(va, 1)?;
        if !ptb_vram_offset.is_multiple_of(PAGE_SIZE) {
            return Err(ErrorKind::InvalidArgument.at(
                "page-aligned ptb vram offset",
                ptb_vram_offset,
                ptb_vram_offset & (PAGE_SIZE - 1),
            ));
        }
        let idx2 = (va >> 39) & 0x1ff;
        let idx1 = (va >> 30) & 0x1ff;
        let idx0 = (va >> 21) & 0x1ff;

        let pdb1_off = self.ensure_child_table(p, vram, carver, self.root_vram_offset, idx2)?;
        let pdb0_off = self.ensure_child_table(p, vram, carver, pdb1_off, idx1)?;

        let entry_off = pdb0_off + idx0 * 8;
        let existing = p.vram_read64(entry_off)?;
        if existing & AMDGPU_PTE_VALID != 0 {
            return Err(ErrorKind::MappingConflict.at("pde0 entry for va", va, existing));
        }

        let pde =
            (self.gmc.vram_to_phys(ptb_vram_offset) & 0x0000_ffff_ffff_f000) | AMDGPU_PTE_VALID;
        p.vram_write64(entry_off, pde)
    }

    /// Unmap `num_blocks` 2 MiB pages starting at `va` by clearing their PDB0
    /// entries. A block's va is free again once its entry is clear, mapped
    /// or only reserved before: the next mapping there invalidates the tlbs,
    /// as every mapping does.
    pub fn unmap_blocks<P: Platform>(
        &mut self,
        p: &P,
        va: u64,
        num_blocks: usize,
    ) -> Result<(), Error> {
        check_block_span(va, num_blocks)?;
        for i in 0..num_blocks {
            let cur_va = va + (i as u64) * BLOCK_SIZE;
            if let Some(pdb0_entry_off) = self.lookup_pdb0_entry_offset(p, cur_va)? {
                p.vram_write64(pdb0_entry_off, 0)?;
            }
            self.release_va(cur_va, 1);
        }
        Ok(())
    }

    pub fn read_pdb0_entry<P: Platform>(&self, p: &P, va: u64) -> Result<Option<u64>, Error> {
        match self.lookup_pdb0_entry_offset(p, va)? {
            Some(off) => Ok(Some(p.vram_read64(off)?)),
            None => Ok(None),
        }
    }

    pub fn mapped_block<P: Platform>(&self, p: &P, va: u64) -> Result<Option<VramBlock>, Error> {
        let Some(pde) = self.read_pdb0_entry(p, va)? else {
            return Ok(None);
        };
        if pde & AMDGPU_PTE_VALID == 0 || pde & AMDGPU_PDE_PTE_GFX12 == 0 {
            return Ok(None);
        }
        let vram = self
            .gmc
            .phys_to_vram(pde & 0x0000_ffff_ffe0_0000)
            .ok_or(ErrorKind::InvalidArgument.at("mapped block outside vram", va, pde))?;
        Ok(Some(VramBlock((vram / BLOCK_SIZE) as u32)))
    }

    pub fn destroy(mut self, vram: &mut BlockAllocator, carver: &mut PageCarver) {
        self.destroy_in_place(vram, carver);
    }

    #[inline(never)]
    pub fn destroy_in_place(&mut self, vram: &mut BlockAllocator, carver: &mut PageCarver) {
        for &off in &self.pt_pages[..self.pt_count] {
            carver.free_pages(vram, off, 1);
        }
        self.pt_count = 0;
        if self.proc_ctx_vram_offset != 0 {
            carver.free_pages(vram, self.proc_ctx_vram_offset, 1);
            self.proc_ctx_vram_offset = 0;
        }
    }

    fn map_one_block<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        va: u64,
        blk: VramBlock,
        mtype: MemType,
    ) -> Result<(), Error> {
        let idx2 = (va >> 39) & 0x1ff;
        let idx1 = (va >> 30) & 0x1ff;
        let idx0 = (va >> 21) & 0x1ff;

        let pdb1_off = self.ensure_child_table(p, vram, carver, self.root_vram_offset, idx2)?;
        let pdb0_off = self.ensure_child_table(p, vram, carver, pdb1_off, idx1)?;

        let entry_off = pdb0_off + idx0 * 8;
        let existing = p.vram_read64(entry_off)?;
        if existing & AMDGPU_PTE_VALID != 0 {
            return Err(ErrorKind::MappingConflict.at("pde0 entry for va", va, existing));
        }

        let pde_val = make_huge_pde(self.gmc.vram_to_phys(blk.offset()), mtype);
        p.vram_write64(entry_off, pde_val)
    }

    fn ensure_child_table<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        parent_off: u64,
        idx: u64,
    ) -> Result<u64, Error> {
        let entry_off = parent_off + idx * 8;
        let cur = p.vram_read64(entry_off)?;
        if cur & AMDGPU_PTE_VALID != 0 {
            if cur & AMDGPU_PDE_PTE_GFX12 != 0 {
                return Err(ErrorKind::MappingConflict.at(
                    "directory entry is a leaf",
                    entry_off,
                    cur,
                ));
            }
            return self.child_table(entry_off, cur);
        }

        if self.pt_count >= MAX_TRACKED_PT_PAGES {
            return Err(ErrorKind::AddressSpaceFull
                .at("page table pages", entry_off, self.pt_count)
                .want(MAX_TRACKED_PT_PAGES));
        }
        let child_off = carver.alloc_page(vram)?;
        if let Err(e) = p.vram_zero(child_off, PAGE_SIZE as usize) {
            carver.free_pages(vram, child_off, 1);
            return Err(e);
        }
        self.pt_pages[self.pt_count] = child_off;
        self.pt_count += 1;

        let pde = (self.gmc.vram_to_phys(child_off) & 0x0000_ffff_ffff_f000) | AMDGPU_PTE_VALID;
        p.vram_write64(entry_off, pde)?;
        Ok(child_off)
    }

    fn child_table(&self, entry_off: u64, pde: u64) -> Result<u64, Error> {
        self.gmc
            .phys_to_vram(pde & 0x0000_ffff_ffff_f000)
            .ok_or(ErrorKind::InvalidArgument.at("directory entry outside vram", entry_off, pde))
    }

    fn lookup_pdb0_entry_offset<P: Platform>(&self, p: &P, va: u64) -> Result<Option<u64>, Error> {
        let idx2 = (va >> 39) & 0x1ff;
        let idx1 = (va >> 30) & 0x1ff;
        let idx0 = (va >> 21) & 0x1ff;

        let pde2 = p.vram_read64(self.root_vram_offset + idx2 * 8)?;
        if pde2 & AMDGPU_PTE_VALID == 0 {
            return Ok(None);
        }
        let pdb1_off = self.child_table(self.root_vram_offset + idx2 * 8, pde2)?;

        let pde1 = p.vram_read64(pdb1_off + idx1 * 8)?;
        if pde1 & AMDGPU_PTE_VALID == 0 {
            return Ok(None);
        }
        let pdb0_off = self.child_table(pdb1_off + idx1 * 8, pde1)?;
        Ok(Some(pdb0_off + idx0 * 8))
    }
}

fn check_block_span(va: u64, num_blocks: usize) -> Result<(), Error> {
    let end = (num_blocks as u64)
        .checked_mul(BLOCK_SIZE)
        .and_then(|size| va.checked_add(size));
    if !va.is_multiple_of(BLOCK_SIZE) || end.is_none() {
        return Err(ErrorKind::InvalidArgument.at("block-aligned va span", va, num_blocks));
    }
    Ok(())
}

/// Encode a GFX12 4 KiB leaf PTE in a PTB from a physical VRAM address
/// (`gmc_v12_0.c:450-469`, `amdgpu_vm_pt.c:684-697`).
#[inline]
pub const fn make_pte(vram_phys_addr: u64, perms: PagePerms, mtype: MemType) -> u64 {
    // gfx12 marks every 4 KiB entry as a pte (`gmc_v12_0.c:540`, `:648`);
    // without the mark the card does not walk it.
    let flags = AMDGPU_PTE_IS_PTE | AMDGPU_PTE_VALID | perms.pte_bits() | mtype.pte_bits();
    (vram_phys_addr & 0x0000_ffff_ffff_f000) | flags
}

/// Encode a GFX12 2 MiB huge-page PDE at level PDB0 from a physical VRAM address.
///
/// Setting `AMDGPU_PDE_PTE_GFX12` (bit 63) tells the GFX12 walker that this
/// PDB0 entry terminates the walk and maps a 2 MiB physical VRAM block directly.
/// Every mapping is executable, as mesa and tinygrad map all memory: the CP
/// fetches shaders and indirect buffers from ordinary memory.
#[inline]
pub const fn make_huge_pde(vram_phys_addr: u64, mtype: MemType) -> u64 {
    let flags = AMDGPU_PDE_PTE_GFX12
        | AMDGPU_PTE_VALID
        | AMDGPU_PTE_READABLE
        | AMDGPU_PTE_WRITEABLE
        | AMDGPU_PTE_EXECUTABLE
        | mtype.pte_bits();
    (vram_phys_addr & 0x0000_ffff_ffe0_0000) | flags
}
