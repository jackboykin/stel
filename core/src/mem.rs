use super::error::{Error, ErrorKind};

pub const PAGE_SIZE: u64 = 4096;
pub const BLOCK_SIZE: u64 = 2 * 1024 * 1024;
pub const BLOCK_SHIFT: u32 = 21;
pub const PAGE_SHIFT: u32 = 12;
pub const PAGES_PER_BLOCK: usize = (BLOCK_SIZE / PAGE_SIZE) as usize;

/// 256 * 64 = 16,384 blocks = 32 GiB maximum VRAM tracked without allocation.
const BITMAP_WORDS: usize = 256;
pub const MAX_BLOCKS: usize = BITMAP_WORDS * 64;

/// Maximum number of 2 MiB blocks that can be carved into 4 KiB pages (16 * 512 = 8192 pages = 32 MiB).
const MAX_CARVED_BLOCKS: usize = 16;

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

#[derive(Debug, Clone, Copy)]
pub struct BlockAllocator {
    total_blocks: u32,
    free_blocks: u32,
    bitmap: [u64; BITMAP_WORDS],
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
            free_blocks: 0,
            bitmap: [u64::MAX; BITMAP_WORDS],
        }
    }

    pub fn init(&mut self, vram_bytes: u64) -> Result<(), Error> {
        let blocks = vram_bytes / BLOCK_SIZE;
        if blocks == 0 || blocks > MAX_BLOCKS as u64 {
            return Err(ErrorKind::UnsupportedHardware
                .at("vram blocks", 0u8, blocks)
                .want(MAX_BLOCKS));
        }
        self.bitmap = [u64::MAX; BITMAP_WORDS];
        let full_words = (blocks / 64) as usize;
        let rem_bits = blocks % 64;

        let mut word_idx = 0;
        while word_idx < full_words {
            self.bitmap[word_idx] = 0;
            word_idx += 1;
        }
        if rem_bits > 0 {
            self.bitmap[full_words] = !((1u64 << rem_bits) - 1);
        }

        self.total_blocks = blocks as u32;
        self.free_blocks = blocks as u32;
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
            self.mark_used(blk);
        }
    }

    pub fn alloc_block(&mut self) -> Result<VramBlock, Error> {
        if self.free_blocks == 0 {
            return Err(self.exhausted(1));
        }
        let mut word_idx = 0;
        while word_idx < BITMAP_WORDS {
            let inv = !self.bitmap[word_idx];
            if inv != 0 {
                let bit = inv.trailing_zeros();
                let block = (word_idx as u32) * 64 + bit;
                if block >= self.total_blocks {
                    break;
                }
                self.bitmap[word_idx] |= 1u64 << bit;
                self.free_blocks -= 1;
                return Ok(VramBlock(block));
            }
            word_idx += 1;
        }
        Err(self.exhausted(1))
    }

    pub fn alloc_contiguous(&mut self, count: u32) -> Result<VramBlock, Error> {
        if count == 0 {
            return Err(ErrorKind::InvalidArgument.at("contiguous block count", 0u8, count));
        }
        if count == 1 {
            return self.alloc_block();
        }
        if count > self.free_blocks {
            return Err(self.exhausted(count));
        }
        let mut run_start = 0u32;
        let mut run_len = 0u32;
        for blk in 0..self.total_blocks {
            if !self.is_used(blk) {
                if run_len == 0 {
                    run_start = blk;
                }
                run_len += 1;
                if run_len == count {
                    for b in run_start..(run_start + count) {
                        self.mark_used(b);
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
            .at("free vram blocks", 0u8, self.free_blocks)
            .want(count)
    }

    pub fn free_block(&mut self, block: VramBlock) {
        if block.0 >= self.total_blocks {
            return;
        }
        let word_idx = (block.0 / 64) as usize;
        let mask = 1u64 << (block.0 % 64);
        if self.bitmap[word_idx] & mask != 0 {
            self.bitmap[word_idx] &= !mask;
            self.free_blocks += 1;
        }
    }

    pub const fn total_blocks(&self) -> u32 {
        self.total_blocks
    }

    pub const fn free_blocks(&self) -> u32 {
        self.free_blocks
    }

    pub const fn free_bytes(&self) -> u64 {
        (self.free_blocks as u64) << BLOCK_SHIFT
    }

    pub fn is_used(&self, block: u32) -> bool {
        if block >= self.total_blocks {
            return true;
        }
        let word_idx = (block / 64) as usize;
        let mask = 1u64 << (block % 64);
        (self.bitmap[word_idx] & mask) != 0
    }

    fn mark_used(&mut self, block: u32) {
        if block >= self.total_blocks {
            return;
        }
        let word_idx = (block / 64) as usize;
        let mask = 1u64 << (block % 64);
        if self.bitmap[word_idx] & mask == 0 {
            self.bitmap[word_idx] |= mask;
            self.free_blocks -= 1;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct CarvedBlock {
    in_use: bool,
    block: VramBlock,
    page_bitmap: [u64; 8],
    free_pages: u16,
}

impl CarvedBlock {
    const fn empty() -> Self {
        Self {
            in_use: false,
            block: VramBlock(0),
            page_bitmap: [0; 8],
            free_pages: 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PageCarver {
    slabs: [CarvedBlock; MAX_CARVED_BLOCKS],
}

impl Default for PageCarver {
    fn default() -> Self {
        Self::new()
    }
}

impl PageCarver {
    pub const fn new() -> Self {
        Self {
            slabs: [CarvedBlock::empty(); MAX_CARVED_BLOCKS],
        }
    }

    /// One free 4 KiB page: of a block already carved while one has room,
    /// then of a block taken from `vram`.
    pub fn alloc_page(&mut self, vram: &mut BlockAllocator) -> Result<Page, Error> {
        for slab in &mut self.slabs {
            if slab.in_use
                && let Some(page) = claim_page(&mut slab.page_bitmap)
            {
                slab.free_pages -= 1;
                return Ok(slab.block.page(page));
            }
        }
        let unused = self
            .slabs
            .iter_mut()
            .find(|slab| !slab.in_use)
            .ok_or(ErrorKind::OutOfVram.at("carved block slots", 0u8, MAX_CARVED_BLOCKS))?;
        let block = vram.alloc_block()?;
        *unused = CarvedBlock {
            in_use: true,
            block,
            page_bitmap: [1, 0, 0, 0, 0, 0, 0, 0],
            free_pages: PAGES_PER_BLOCK as u16 - 1,
        };
        Ok(block.page(0))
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
    /// `vram`.
    pub fn free_page(&mut self, vram: &mut BlockAllocator, page: Page) {
        let blk_id = page.0 >> (BLOCK_SHIFT - PAGE_SHIFT);
        let page = page.0 as usize % PAGES_PER_BLOCK;
        for slab in &mut self.slabs {
            if slab.in_use && slab.block.0 == blk_id {
                let mask = 1u64 << (page % 64);
                if slab.page_bitmap[page / 64] & mask != 0 {
                    slab.page_bitmap[page / 64] &= !mask;
                    slab.free_pages += 1;
                }
                if slab.free_pages as usize == PAGES_PER_BLOCK {
                    let blk = slab.block;
                    *slab = CarvedBlock::empty();
                    vram.free_block(blk);
                }
                return;
            }
        }
    }
}

/// Claim the lowest free page of a carved block's bitmap.
fn claim_page(bitmap: &mut [u64; 8]) -> Option<usize> {
    for (w, word) in bitmap.iter_mut().enumerate() {
        if *word != u64::MAX {
            let bit = (!*word).trailing_zeros() as usize;
            *word |= 1 << bit;
            return Some(w * 64 + bit);
        }
    }
    None
}
