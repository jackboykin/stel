/// `W * 64` numbered slots, each taken or clear. A slot past the end is
/// taken, and taking or clearing it changes nothing.
#[derive(Debug, Clone, Copy)]
pub struct Bits<const W: usize>([u64; W]);

impl<const W: usize> Bits<W> {
    /// The slots below `n` clear, and the rest taken.
    pub const fn clear_below(n: u32) -> Self {
        let mut words = [u64::MAX; W];
        let mut w = 0;
        while w < W {
            let base = w as u64 * 64;
            let n = n as u64;
            if n >= base + 64 {
                words[w] = 0;
            } else if n > base {
                words[w] = !((1 << (n - base)) - 1);
            }
            w += 1;
        }
        Self(words)
    }

    pub const fn is_set(&self, i: u32) -> bool {
        let w = (i / 64) as usize;
        w >= W || self.0[w] & (1 << (i % 64)) != 0
    }

    pub const fn set(&mut self, i: u32) {
        let w = (i / 64) as usize;
        if w < W {
            self.0[w] |= 1 << (i % 64);
        }
    }

    pub const fn clear(&mut self, i: u32) {
        let w = (i / 64) as usize;
        if w < W {
            self.0[w] &= !(1 << (i % 64));
        }
    }

    /// The lowest clear slot from `lo` up to but not including `hi`.
    pub fn first_clear(&self, lo: u32, hi: u32) -> Option<u32> {
        let mut i = lo;
        while i < hi {
            let w = (i / 64) as usize;
            if w >= W {
                return None;
            }
            let clear = !self.0[w] & (u64::MAX << (i % 64));
            if clear != 0 {
                let at = i - i % 64 + clear.trailing_zeros();
                return if at < hi { Some(at) } else { None };
            }
            i = i - i % 64 + 64;
        }
        None
    }

    pub const fn count_clear(&self) -> u32 {
        let mut n = 0;
        let mut w = 0;
        while w < W {
            n += self.0[w].count_zeros();
            w += 1;
        }
        n
    }
}
