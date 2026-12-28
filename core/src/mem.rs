use super::bits::Bits;
use super::error::{Error, ErrorKind};

pub const PAGE_SIZE: u64 = 4096;
pub const BLOCK_SIZE: u64 = 2 * 1024 * 1024;
pub const BLOCK_SHIFT: u32 = 21;
pub const PAGE_SHIFT: u32 = 12;
pub const PAGES_PER_BLOCK: usize = (BLOCK_SIZE / PAGE_SIZE) as usize;

/// 256 * 64 = 16,384 blocks = 32 GiB maximum VRAM tracked without allocation.
const BITMAP_WORDS: usize = 256;
pub const MAX_BLOCKS: usize = BITMAP_WORDS * 64;

/// Blocks that may be carved into 4 KiB pages at once: 32768 pages, 128 MiB.
const MAX_CARVED_BLOCKS: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramBlock(pub u32);

impl VramBlock {
    /// The block that holds vram offset `offset`.
    #[inline]
    pub const fn holding(offset: u64) -> Self {
        Self((offset >> BLOCK_SHIFT) as u32)
    }

    #[inline]
    pub const fn offset(self) -> u64 {
        (self.0 as u64) << BLOCK_SHIFT
    }

    /// Byte `byte` of the block. One past its end wraps into it.
    #[inline]
    pub const fn at(self, byte: u64) -> VramAt {
        VramAt(self.offset() | (byte & (BLOCK_SIZE - 1)))
    }

    /// Page `index` of the block. One past its end wraps into it.
    #[inline]
    pub const fn page(self, index: usize) -> Page {
        let shift = BLOCK_SHIFT - PAGE_SHIFT;
        Page((self.0 << shift) | (index % PAGES_PER_BLOCK) as u32)
    }
}

/// A 4 KiB page of vram, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page(u32);

impl Page {
    /// The page that holds vram offset `offset`.
    #[inline]
    pub(super) const fn holding(offset: u64) -> Self {
        Self((offset >> PAGE_SHIFT) as u32)
    }

    #[inline]
    pub const fn offset(self) -> u64 {
        (self.0 as u64) << PAGE_SHIFT
    }

    /// Byte `byte` of the page. One past its end wraps into it.
    #[inline]
    pub const fn at(self, byte: u64) -> VramAt {
        VramAt(self.offset() | (byte & (PAGE_SIZE - 1)))
    }
}

/// A byte of vram, by its offset. It is made only as a byte of a block or of
/// a page, so reaching for a word of one never lands in another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramAt(u64);

impl VramAt {
    #[inline]
    pub const fn offset(self) -> u64 {
        self.0
    }
}

/// The 2 MiB blocks of vram. Every slot at or past the total is taken, so
/// the clear ones are the free blocks.
#[derive(Debug, Clone, Copy)]
pub struct BlockAllocator {
    total_blocks: u32,
    bits: Bits<BITMAP_WORDS>,
}

impl Default for BlockAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl BlockAllocator {
    pub const fn new() -> Self {
        Self {
            total_blocks: 0,
            bits: Bits::clear_below(0),
        }
    }

    pub fn init(&mut self, vram_bytes: u64) -> Result<(), Error> {
        let blocks = vram_bytes / BLOCK_SIZE;
        if blocks == 0 || blocks > MAX_BLOCKS as u64 {
            return Err(ErrorKind::UnsupportedHardware
                .at("vram blocks", 0u8, blocks)
                .want(MAX_BLOCKS));
        }
        self.total_blocks = blocks as u32;
        self.bits = Bits::clear_below(self.total_blocks);
        Ok(())
    }

    pub fn reserve_range(&mut self, byte_offset: u64, byte_len: u64) {
        if byte_len == 0 || self.total_blocks == 0 {
            return;
        }
        let end = byte_offset.saturating_add(byte_len);
        let first = (byte_offset / BLOCK_SIZE).min(self.total_blocks as u64) as u32;
        let last_excl = end.div_ceil(BLOCK_SIZE).min(self.total_blocks as u64) as u32;
        for blk in first..last_excl {
            self.bits.set(blk);
        }
    }

    pub fn alloc_block(&mut self) -> Result<VramBlock, Error> {
        let Some(block) = self.bits.first_clear(0, self.total_blocks) else {
            return Err(self.exhausted(1));
        };
        self.bits.set(block);
        Ok(VramBlock(block))
    }

    pub fn alloc_contiguous(&mut self, count: u32) -> Result<VramBlock, Error> {
        if count == 0 {
            return Err(ErrorKind::InvalidArgument.at("contiguous block count", 0u8, count));
        }
        if count == 1 {
            return self.alloc_block();
        }
        let mut run_start = 0u32;
        let mut run_len = 0u32;
        for blk in 0..self.total_blocks {
            if !self.bits.is_set(blk) {
                if run_len == 0 {
                    run_start = blk;
                }
                run_len += 1;
                if run_len == count {
                    for b in run_start..(run_start + count) {
                        self.bits.set(b);
                    }
                    return Ok(VramBlock(run_start));
                }
            } else {
                run_len = 0;
            }
        }
        Err(self.exhausted(count))
    }

    fn exhausted(&self, count: u32) -> Error {
        ErrorKind::OutOfVram
            .at("free vram blocks", 0u8, self.free_blocks())
            .want(count)
    }

    pub fn free_block(&mut self, block: VramBlock) {
        if block.0 < self.total_blocks {
            self.bits.clear(block.0);
        }
    }

    pub const fn free_blocks(&self) -> u32 {
        self.bits.count_clear()
    }

    pub const fn free_bytes(&self) -> u64 {
        (self.free_blocks() as u64) << BLOCK_SHIFT
    }

    pub const fn is_used(&self, block: u32) -> bool {
        self.bits.is_set(block)
    }
}

#[derive(Debug, Clone, Copy)]
struct CarvedBlock {
    block: VramBlock,
    pages: Bits<{ PAGES_PER_BLOCK / 64 }>,
}

#[derive(Debug, Clone, Copy)]
pub struct PageCarver {
    slabs: [Option<CarvedBlock>; MAX_CARVED_BLOCKS],
    /// Pages promised and not yet taken: at least as many are free.
    promised: usize,
}

impl Default for PageCarver {
    fn default() -> Self {
        Self::new()
    }
}

impl PageCarver {
    pub const fn new() -> Self {
        Self {
            slabs: [None; MAX_CARVED_BLOCKS],
            promised: 0,
        }
    }

    fn spare(&self) -> usize {
        let free = self.slabs.iter().flatten().fold(0usize, |free, slab| {
            free.saturating_add(slab.pages.count_clear() as usize)
        });
        free.saturating_sub(self.promised)
    }

    /// Set `count` pages aside for the caller to `take`, or refuse them all.
    pub fn promise(&mut self, vram: &mut BlockAllocator, count: usize) -> Result<(), Error> {
        let short = count.saturating_sub(self.spare());
        let wanted = short.saturating_add(PAGES_PER_BLOCK - 1) / PAGES_PER_BLOCK;
        let unused = self.slabs.iter().fold(0usize, |unused, slot| {
            unused.saturating_add(usize::from(slot.is_none()))
        });
        let room = unused.min(vram.free_blocks() as usize);
        if wanted > room {
            return Err(ErrorKind::OutOfVram
                .at("blocks to carve pages of", 0u8, room)
                .want(wanted));
        }
        let unused = self.slabs.iter_mut().filter(|slot| slot.is_none());
        for slot in unused.take(wanted) {
            *slot = Some(CarvedBlock {
                block: vram.alloc_block()?,
                pages: Bits::clear_below(PAGES_PER_BLOCK as u32),
            });
        }
        self.promised = self.promised.saturating_add(count);
        Ok(())
    }

    /// A promised page: it fails only where none was.
    pub fn take(&mut self) -> Result<Page, Error> {
        let none = ErrorKind::OutOfVram.at("promised pages", 0u8, self.promised);
        self.promised = self.promised.checked_sub(1).ok_or(none)?;
        let mut slabs = self.slabs.iter_mut().flatten();
        let taken = slabs.find_map(|slab| {
            let page = slab.pages.first_clear(0, PAGES_PER_BLOCK as u32)?;
            slab.pages.set(page);
            Some(slab.block.page(page as usize))
        });
        taken.ok_or(none)
    }

    /// One free 4 KiB page: of a block already carved while one has room,
    /// then of a block taken from `vram`.
    pub fn alloc_page(&mut self, vram: &mut BlockAllocator) -> Result<Page, Error> {
        self.promise(vram, 1)?;
        self.take()
    }

    /// `N` pages, or none: what was taken goes back if not all can be had.
    pub fn alloc_pages<const N: usize>(
        &mut self,
        vram: &mut BlockAllocator,
    ) -> Result<[Page; N], Error> {
        let mut pages = [Page(0); N];
        for i in 0..N {
            match self.alloc_page(vram) {
                Ok(page) => pages[i] = page,
                Err(e) => {
                    for &taken in &pages[..i] {
                        self.free_page(vram, taken);
                    }
                    return Err(e);
                }
            }
        }
        Ok(pages)
    }

    /// Give back `page`. A block whose pages are all free again returns to
    /// `vram`, unless a promise rests on it.
    pub fn free_page(&mut self, vram: &mut BlockAllocator, page: Page) {
        let blk_id = page.0 >> (BLOCK_SHIFT - PAGE_SHIFT);
        let page = page.0 % PAGES_PER_BLOCK as u32;
        let whole = |slab: &CarvedBlock| slab.pages.count_clear() as usize == PAGES_PER_BLOCK;
        let mut slabs = self.slabs.iter_mut().flatten();
        if let Some(slab) = slabs.find(|slab| slab.block.0 == blk_id) {
            slab.pages.clear(page);
        }
        let mut spare = self.spare();
        for slot in &mut self.slabs {
            if spare < PAGES_PER_BLOCK {
                return;
            }
            if let Some(slab) = slot.take_if(|slab| whole(slab)) {
                vram.free_block(slab.block);
                spare -= PAGES_PER_BLOCK;
            }
        }
    }
}
