use core::ops::Neg;

pub(super) trait Round2 {
    fn round2(self, n: u32) -> Self;
}

macro_rules! round2 {
    ($($number:ty)*) => {
        $(impl Round2 for $number {
            fn round2(self, n: u32) -> Self {
                if n == 0 { self } else { (self + (1 << (n - 1))) >> n }
            }
        })*
    };
}

round2!(i32 i64 usize);

pub(super) fn round2<T: Round2>(x: T, n: u32) -> T {
    x.round2(n)
}

pub(super) fn round2_signed<T>(x: T, n: u32) -> T
where
    T: Round2 + Neg<Output = T> + PartialOrd + Default,
{
    if x >= T::default() {
        round2(x, n)
    } else {
        -round2(-x, n)
    }
}

pub(super) fn clip1(x: i32, bit_depth: i32) -> u16 {
    x.clamp(0, (1i32 << bit_depth) - 1) as u16
}

pub(super) fn ceil_log2(x: u32) -> u32 {
    if x < 2 {
        0
    } else {
        32 - (x - 1).leading_zeros()
    }
}
