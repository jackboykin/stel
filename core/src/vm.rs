use super::bits::Bits;
use super::error::{Error, ErrorKind};
use super::gmc::v12_0::{GmcConfig, MmhubContext};
use super::list::List;
use super::mem::{
    BLOCK_SIZE, BlockAllocator, MAX_BLOCKS, PAGE_SIZE, PAGES_PER_BLOCK, Page, PageCarver, VramAt,
    VramBlock,
};
use super::nbif::v6_3_1::Hdp;
use super::platform::Platform;
use super::vm_defs::{
    AMDGPU_PDE_PTE_GFX12, AMDGPU_PTE_EXECUTABLE, AMDGPU_PTE_IS_PTE, AMDGPU_PTE_READABLE,
    AMDGPU_PTE_SNOOPED, AMDGPU_PTE_SYSTEM, AMDGPU_PTE_VALID, AMDGPU_PTE_WRITEABLE, MTYPE_NC,
    MTYPE_UC,
};

/// The first block of every address space is here, so that a register the
/// whole card shares can name it. Low addresses stay unmapped, so a null
/// pointer faults.
pub const USER_VA_BASE: u64 = 0x1_0000_0000;

pub const MAX_VM_PFN: u64 = 1u64 << 36;

const GFX12_MTYPE_SHIFT: u64 = 54;

/// The rest of an address space, as many 2 MiB blocks as the block bitmap
/// holds, twice this card's vram.
/// Every mapping is vram, so live va never exceeds it, and freed va is
/// reused, so the tables stay within the window's.
///
/// Each space has its own, which comes back after `WINDOWS` more. The
/// card's caches know a process only by its vmid, which the scheduler may
/// hand to another in the middle of a submission: at an address both use,
/// one would run the other's shaders.
const VA_WINDOW_BLOCKS: usize = MAX_BLOCKS;

pub const VA_WINDOW_BYTES: u64 = VA_WINDOW_BLOCKS as u64 * BLOCK_SIZE;

const WINDOWS: u64 = (1 << 47) / VA_WINDOW_BYTES - 1;

/// Page-table pages an address space can need: the root, the PDB1 page and
/// the PDB0 pages (each 1 GiB of 2 MiB entries) of its window, and one of
/// each for the first block.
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

/// Adjacent 4 KiB pages the card reaches by bus address.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusRun {
    pub bus_addr: u64,
    pub pages: u32,
    pub pad: u32,
}

impl BusRun {
    pub const fn new(bus_addr: u64, pages: u32) -> Self {
        Self {
            bus_addr,
            pages,
            pad: 0,
        }
    }
}

/// What a leaf names: a frame of vram by its offset, or a host page by its
/// bus address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    Vram(u64),
    Bus(u64),
}

const PTE_ADDR_MASK: u64 = 0x0000_ffff_ffff_f000;
const HUGE_ADDR_MASK: u64 = 0x0000_ffff_ffe0_0000;

/// The PTE fragment field (`amdgpu_vm.h`, bits 7..12). Each cu's l1 tlb
/// caches a leaf at this size, not its level's, so a 2 MiB leaf says 2 MiB.
const fn fragment(mask: u64) -> u64 {
    let log2_pages = (!mask & PTE_ADDR_MASK).count_ones() as u64;
    log2_pages << 7
}
const BUS_ADDR_LIMIT: u64 = 1u64 << 48;

pub(super) struct BusCursor<'a> {
    runs: &'a [BusRun],
    index: usize,
    offset: u32,
}

impl<'a> BusCursor<'a> {
    pub(super) const fn new(runs: &'a [BusRun]) -> Self {
        Self {
            runs,
            index: 0,
            offset: 0,
        }
    }

    fn current(&self) -> Option<(u64, u32)> {
        let run = self.runs.get(self.index)?;
        let rem = run.pages.saturating_sub(self.offset);
        Some((
            run.bus_addr
                .wrapping_add(u64::from(self.offset) * PAGE_SIZE),
            rem,
        ))
    }

    pub(super) fn advance(&mut self, mut pages: u32) {
        while pages > 0 {
            let Some(run) = self.runs.get(self.index) else {
                break;
            };
            let rem = run.pages.saturating_sub(self.offset);
            if pages < rem {
                self.offset = self.offset.wrapping_add(pages);
                return;
            }
            pages = pages.saturating_sub(rem);
            self.index = self.index.wrapping_add(1);
            self.offset = 0;
        }
    }

    pub(super) fn take_huge(&mut self) -> Option<u64> {
        let (addr, rem) = self.current()?;
        if rem >= PAGES_PER_BLOCK as u32 && addr.is_multiple_of(BLOCK_SIZE) {
            self.advance(PAGES_PER_BLOCK as u32);
            Some(addr)
        } else {
            None
        }
    }

    pub(super) fn next_page(&mut self) -> Option<u64> {
        let (addr, _) = self.current()?;
        self.advance(1);
        Some(addr)
    }
}

/// How many 2 MiB slots `runs` span, and how many of those need a table.
pub(super) fn validate_bus_runs(runs: &[BusRun]) -> Result<(usize, usize), Error> {
    if runs.is_empty() {
        return Err(ErrorKind::InvalidArgument.at("bus runs", 0u8, 0u8));
    }
    let mut total_pages = 0u64;
    for run in runs {
        if run.pages == 0 || run.bus_addr == 0 || run.bus_addr & !PTE_ADDR_MASK != 0 {
            return Err(ErrorKind::InvalidArgument.at("bus run address", run.bus_addr, run.pages));
        }
        run.bus_addr
            .checked_add(u64::from(run.pages) * PAGE_SIZE)
            .filter(|&end| end <= BUS_ADDR_LIMIT)
            .ok_or(ErrorKind::InvalidArgument.at("bus run end", run.bus_addr, run.pages))?;
        total_pages = total_pages
            .checked_add(u64::from(run.pages))
            .ok_or(ErrorKind::InvalidArgument.at("bus page count", 0u8, run.pages))?;
    }
    let slots = usize::try_from(total_pages.div_ceil(PAGES_PER_BLOCK as u64))
        .ok()
        .filter(|&n| n <= VA_WINDOW_BLOCKS)
        .ok_or(
            ErrorKind::AddressSpaceFull
                .at("bus va blocks", 0u8, total_pages)
                .want(VA_WINDOW_BLOCKS),
        )?;
    let mut cursor = BusCursor::new(runs);
    let mut ptbs = 0usize;
    for _ in 0..slots {
        if cursor.take_huge().is_none() {
            ptbs = ptbs.saturating_add(1);
            cursor.advance(PAGES_PER_BLOCK as u32);
        }
    }
    Ok((slots, ptbs))
}

/// GPU access permissions for a GFX12 leaf entry (`amdgpu_vm.h:65-68`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagePerms {
    Ro,
    Rx,
    Rw,
    Rwx,
}

impl PagePerms {
    pub const fn pte_bits(self) -> u64 {
        match self {
            Self::Ro => AMDGPU_PTE_READABLE,
            Self::Rx => AMDGPU_PTE_READABLE | AMDGPU_PTE_EXECUTABLE,
            Self::Rw => AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE,
            Self::Rwx => AMDGPU_PTE_READABLE | AMDGPU_PTE_WRITEABLE | AMDGPU_PTE_EXECUTABLE,
        }
    }
}

/// Process address space ids: 16 bits on the card, 0 meaning none. They are
/// handed out cyclically, as amdgpu does (`amdgpu_ids.c`), so a freed id comes
/// back as late as possible and a fault still in the interrupt ring cannot
/// name its next owner.
#[derive(Debug, Clone, Copy)]
pub struct PasidMap {
    used: Bits<1024>,
    last: u16,
}

impl PasidMap {
    pub const fn new() -> Self {
        let mut used = Bits::clear_below(1 << 16);
        used.set(0);
        Self { used, last: 0 }
    }

    pub fn alloc(&mut self) -> Result<u16, Error> {
        let start = (self.last as u32 + 1) & 0xffff;
        let id = self
            .used
            .first_clear(start, 1 << 16)
            .or_else(|| self.used.first_clear(0, start))
            .ok_or(ErrorKind::PasidsExhausted.at("free pasids", 0u8, 0u8))?;
        self.used.set(id);
        self.last = id as u16;
        Ok(id as u16)
    }

    pub fn free(&mut self, id: u16) {
        if id != 0 {
            self.used.clear(id as u32);
        }
    }
}

impl Default for PasidMap {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug)]
pub struct AddressSpace {
    pub pasid: u16,
    pub root: Page,
    pub proc_ctx: Page,
    gmc: GmcConfig,
    va: BlockAllocator,
    pt_pages: List<Page, MAX_TRACKED_PT_PAGES>,
    active_queues: u32,
    video_queues: u32,
    video_context: Option<MmhubContext>,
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
        let ptr = slot.as_mut_ptr();
        // SAFETY: `AddressSpace` consists of plain integer/array fields whose
        // all-zero bit pattern is valid, and every field is then set below.
        // The two pages are the last thing that can be refused, so nothing
        // is ever taken back.
        unsafe {
            core::ptr::write_bytes(ptr, 0, 1);
            (*ptr).va.init(VA_WINDOW_BYTES)?;
            let [root, proc_ctx] = carver.alloc_pages(vram)?;
            (&raw mut (*ptr).pasid).write(pasid);
            (&raw mut (*ptr).root).write(root);
            (&raw mut (*ptr).proc_ctx).write(proc_ctx);
            (&raw mut (*ptr).gmc).write(*gmc);
            (*ptr).pt_pages.push(root);
            (&raw mut (*ptr).active_queues).write(0);
            (&raw mut (*ptr).video_queues).write(0);
            (&raw mut (*ptr).video_context).write(None);
            p.vram_zero(root.at(0), PAGE_SIZE as usize);
            p.vram_zero(proc_ctx.at(0), PAGE_SIZE as usize);
        }
        Ok(())
    }

    #[inline]
    pub const fn has_active_queues(&self) -> bool {
        self.active_queues > 0
    }

    pub const fn has_video_queues(&self) -> bool {
        self.video_queues > 0
    }

    pub(super) const fn is_last_video_queue(&self) -> bool {
        self.video_queues == 1
    }

    pub(super) const fn video_context(&self) -> Option<MmhubContext> {
        self.video_context
    }

    pub(super) fn note_video_queue_added(&mut self, context: MmhubContext) {
        self.video_queues = self.video_queues.saturating_add(1);
        self.video_context = Some(context);
    }

    pub(super) fn note_video_queue_removed(&mut self) -> Option<MmhubContext> {
        self.video_queues = self.video_queues.saturating_sub(1);
        (self.video_queues == 0)
            .then(|| self.video_context.take())
            .flatten()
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
        (self.gmc.vram_to_phys(self.root.offset()) & !0xfff) | AMDGPU_PTE_VALID
    }

    pub fn reserve_va(&mut self, num_blocks: usize) -> Result<u64, Error> {
        let full = || {
            ErrorKind::AddressSpaceFull
                .at("va blocks", 0u8, num_blocks)
                .want(VA_WINDOW_BLOCKS)
        };
        let count = u32::try_from(num_blocks).map_err(|_| full())?;
        // The first block is not next to the second.
        let apart = (count > 1 && !self.va.is_used(0)).then(|| self.va.alloc_block());
        let first = self.va.alloc_contiguous(count);
        if let Some(Ok(apart)) = apart {
            self.va.free_block(apart);
        }
        Ok(self.va_of(first.map_err(|_| full())?.0))
    }

    fn window(&self) -> u64 {
        (1 + u64::from(self.pasid) % WINDOWS) * VA_WINDOW_BYTES
    }

    fn va_of(&self, block: u32) -> u64 {
        match block {
            0 => USER_VA_BASE,
            _ => self.window() + u64::from(block) * BLOCK_SIZE,
        }
    }

    pub(super) fn release_va(&mut self, va: u64, num_blocks: usize) {
        let first = match va {
            USER_VA_BASE => 0,
            _ => va.wrapping_sub(self.window()) / BLOCK_SIZE,
        };
        for i in 0..num_blocks as u64 {
            if let Ok(block) = u32::try_from(first.wrapping_add(i)) {
                self.va.free_block(VramBlock(block));
            }
        }
    }

    /// Make the tables that lead to `count` blocks' entries from `va` on,
    /// where they are missing, and flush the host data path if any new table
    /// was linked. A table holds nothing until an entry is written to it, so
    /// one made here is safe to leave behind if the caller goes no further.
    /// This is the last step of a mapping that can be refused.
    pub(crate) fn ensure_tables<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        hdp: Hdp,
        va: u64,
        count: usize,
    ) -> Result<(), Error> {
        let end = check_block_span(va, count)?;
        // One table of 2 MiB entries serves a gigabyte: each is visited once.
        let mut wrote = false;
        let mut at = va;
        let res = loop {
            if at >= end {
                break Ok(());
            }
            let [idx2, idx1, _] = table_indexes(at);
            let pdb1 = match self.ensure_child_table(
                p,
                vram,
                carver,
                self.root.at(idx2 * 8),
                &mut wrote,
            ) {
                Ok(pdb1) => pdb1,
                Err(e) => break Err(e),
            };
            if let Err(e) = self.ensure_child_table(p, vram, carver, pdb1.at(idx1 * 8), &mut wrote)
            {
                break Err(e);
            }
            at = (at | ((1 << 30) - 1)).saturating_add(1);
        };
        if wrote {
            hdp.flush(p);
        }
        res
    }

    /// Write `va`'s entry as a 2 MiB leaf naming `frame`, in tables
    /// `ensure_tables` made. It fails only where the tables are not as the
    /// core left them: the entry is set already, or a table that leads to it
    /// is gone.
    pub fn map_leaf<P: Platform>(
        &self,
        p: &P,
        va: u64,
        frame: Frame,
        perms: PagePerms,
        mtype: MemType,
    ) -> Result<(), Error> {
        self.set_entry(p, va, self.leaf(frame, HUGE_ADDR_MASK, perms, mtype))
    }

    /// A block of vram as a leaf. Every mapping is executable, as mesa and
    /// tinygrad map all memory: the command processor fetches shaders and
    /// indirect buffers from ordinary memory.
    pub fn map_block<P: Platform>(
        &self,
        p: &P,
        va: u64,
        blk: VramBlock,
        mtype: MemType,
    ) -> Result<(), Error> {
        self.map_leaf(p, va, Frame::Vram(blk.offset()), PagePerms::Rwx, mtype)
    }

    /// Write `va`'s entry as a table of 4 KiB entries, in the page `ptb`,
    /// each naming what `entries` gives in turn. `None`, and every entry
    /// past the last given, stays unmapped. Once hung, `ptb` is freed when
    /// `va` is unmapped. It fails as `map_leaf` does.
    pub fn map_table<P: Platform>(
        &self,
        p: &P,
        va: u64,
        ptb: Page,
        mtype: MemType,
        entries: impl Iterator<Item = Option<(Frame, PagePerms)>>,
    ) -> Result<(), Error> {
        p.vram_zero(ptb.at(0), PAGE_SIZE as usize);
        for (i, entry) in entries.take(PAGES_PER_BLOCK).enumerate() {
            if let Some((frame, perms)) = entry {
                let pte = self.leaf(frame, PTE_ADDR_MASK, perms, mtype);
                p.vram_write64(ptb.at(i as u64 * 8), pte);
            }
        }
        let pde = (self.gmc.vram_to_phys(ptb.offset()) & PTE_ADDR_MASK) | AMDGPU_PTE_VALID;
        self.set_entry(p, va, pde)
    }

    /// A GFX12 leaf entry, a 4 KiB pte or a 2 MiB pde as `mask` says
    /// (`gmc_v12_0.c:450-469`, `amdgpu_vm_pt.c:684-697`,
    /// `amdgpu_ttm.c:1451-1454`). Every leaf carries bit 63: without it the
    /// card takes a PDB0 entry for a directory and does not walk a PTB entry.
    fn leaf(&self, frame: Frame, mask: u64, perms: PagePerms, mtype: MemType) -> u64 {
        let (addr, system) = match frame {
            Frame::Vram(offset) => (self.gmc.vram_to_phys(offset), 0),
            Frame::Bus(bus) => (bus, AMDGPU_PTE_SYSTEM | AMDGPU_PTE_SNOOPED),
        };
        (addr & mask)
            | fragment(mask)
            | AMDGPU_PTE_IS_PTE
            | AMDGPU_PTE_VALID
            | system
            | perms.pte_bits()
            | mtype.pte_bits()
    }

    pub fn mapped_ptb<P: Platform>(&self, p: &P, va: u64) -> Result<Option<Page>, Error> {
        let Some(entry) = self.entry_of(p, va)? else {
            return Ok(None);
        };
        let pde = p.vram_read64(entry);
        if pde & AMDGPU_PTE_VALID == 0 || pde & AMDGPU_PDE_PTE_GFX12 != 0 {
            return Ok(None);
        }
        self.child_table(entry, pde).map(Some)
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
        self.clear_entries(p, va, num_blocks)?;
        self.release_va(va, num_blocks);
        Ok(())
    }

    pub(super) fn clear_entries(
        &self,
        p: &impl Platform,
        va: u64,
        num_blocks: usize,
    ) -> Result<(), Error> {
        check_block_span(va, num_blocks)?;
        for i in 0..num_blocks {
            let cur_va = va + (i as u64) * BLOCK_SIZE;
            if let Some(entry) = self.entry_of(p, cur_va)? {
                p.vram_write64(entry, 0);
            }
        }
        Ok(())
    }

    pub fn read_pdb0_entry<P: Platform>(&self, p: &P, va: u64) -> Result<Option<u64>, Error> {
        Ok(self.entry_of(p, va)?.map(|entry| p.vram_read64(entry)))
    }

    pub fn mapped_block<P: Platform>(&self, p: &P, va: u64) -> Result<Option<VramBlock>, Error> {
        let Some(pde) = self.read_pdb0_entry(p, va)? else {
            return Ok(None);
        };
        if pde & AMDGPU_PTE_VALID == 0
            || pde & AMDGPU_PDE_PTE_GFX12 == 0
            || pde & AMDGPU_PTE_SYSTEM != 0
        {
            return Ok(None);
        }
        let vram = self
            .gmc
            .phys_to_vram(pde & 0x0000_ffff_ffe0_0000)
            .ok_or(ErrorKind::InvalidArgument.at("mapped block outside vram", va, pde))?;
        Ok(Some(VramBlock::holding(vram)))
    }

    pub(super) fn release_ptbs<P: Platform>(
        &self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
    ) {
        if self.va.free_blocks() as usize == VA_WINDOW_BLOCKS {
            return;
        }
        for b in 0..VA_WINDOW_BLOCKS as u32 {
            if self.va.is_used(b)
                && let Ok(Some(ptb)) = self.mapped_ptb(p, self.va_of(b))
            {
                carver.free_page(vram, ptb);
            }
        }
    }

    /// Give the tables and the process context back. A space has its root
    /// from its first moment, so one with no table page was destroyed
    /// already.
    #[inline(never)]
    pub fn destroy_in_place(&mut self, vram: &mut BlockAllocator, carver: &mut PageCarver) {
        if self.pt_pages.as_slice().is_empty() {
            return;
        }
        for &page in self.pt_pages.as_slice() {
            carver.free_page(vram, page);
        }
        carver.free_page(vram, self.proc_ctx);
        self.pt_pages.clear();
    }

    /// Write `pde` as `va`'s 2 MiB entry, which must be clear.
    fn set_entry<P: Platform>(&self, p: &P, va: u64, pde: u64) -> Result<(), Error> {
        let entry = self.entry_of(p, va)?.ok_or(ErrorKind::MappingConflict.at(
            "tables that lead to va",
            va,
            0u8,
        ))?;
        let existing = p.vram_read64(entry);
        if existing & AMDGPU_PTE_VALID != 0 {
            return Err(ErrorKind::MappingConflict.at("pde0 entry for va", va, existing));
        }
        p.vram_write64(entry, pde);
        Ok(())
    }

    /// The table the directory entry at `entry` leads to, made and hung
    /// there if the entry is clear.
    fn ensure_child_table<P: Platform>(
        &mut self,
        p: &P,
        vram: &mut BlockAllocator,
        carver: &mut PageCarver,
        entry: VramAt,
        wrote: &mut bool,
    ) -> Result<Page, Error> {
        let cur = p.vram_read64(entry);
        if cur & AMDGPU_PTE_VALID != 0 {
            if cur & AMDGPU_PDE_PTE_GFX12 != 0 {
                return Err(ErrorKind::MappingConflict.at(
                    "directory entry is a leaf",
                    entry.offset(),
                    cur,
                ));
            }
            return self.child_table(entry, cur);
        }

        let child = carver.alloc_page(vram)?;
        if !self.pt_pages.push(child) {
            carver.free_page(vram, child);
            return Err(ErrorKind::AddressSpaceFull
                .at(
                    "page table pages",
                    entry.offset(),
                    self.pt_pages.as_slice().len(),
                )
                .want(MAX_TRACKED_PT_PAGES));
        }
        p.vram_zero(child.at(0), PAGE_SIZE as usize);

        let pde =
            (self.gmc.vram_to_phys(child.offset()) & 0x0000_ffff_ffff_f000) | AMDGPU_PTE_VALID;
        p.vram_write64(entry, pde);
        *wrote = true;
        Ok(child)
    }

    fn child_table(&self, entry: VramAt, pde: u64) -> Result<Page, Error> {
        self.gmc
            .phys_to_vram(pde & 0x0000_ffff_ffff_f000)
            .map(Page::holding)
            .ok_or(ErrorKind::InvalidArgument.at(
                "directory entry outside vram",
                entry.offset(),
                pde,
            ))
    }

    /// `va`'s 2 MiB entry, if the tables that lead to it exist.
    fn entry_of<P: Platform>(&self, p: &P, va: u64) -> Result<Option<VramAt>, Error> {
        let [idx2, idx1, idx0] = table_indexes(va);
        let mut table = self.root;
        for idx in [idx2, idx1] {
            let entry = table.at(idx * 8);
            let pde = p.vram_read64(entry);
            if pde & AMDGPU_PTE_VALID == 0 {
                return Ok(None);
            }
            table = self.child_table(entry, pde)?;
        }
        Ok(Some(table.at(idx0 * 8)))
    }
}

/// Which entry of the root, of its 512 GiB table and of that one's 1 GiB
/// table lead to `va`.
const fn table_indexes(va: u64) -> [u64; 3] {
    [(va >> 39) & 0x1ff, (va >> 30) & 0x1ff, (va >> 21) & 0x1ff]
}

/// Where `num_blocks` blocks from `va` end, if they start on a block and end
/// within the address space.
pub(super) fn check_block_span(va: u64, num_blocks: usize) -> Result<u64, Error> {
    (num_blocks as u64)
        .checked_mul(BLOCK_SIZE)
        .and_then(|size| va.checked_add(size))
        .filter(|_| va.is_multiple_of(BLOCK_SIZE))
        .ok_or(ErrorKind::InvalidArgument.at("block-aligned va span", va, num_blocks))
}
