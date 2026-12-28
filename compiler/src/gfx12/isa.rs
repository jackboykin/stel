/// What AMD's description says an instruction's operands are, in the encoding
/// it is listed under here. A size is in dwords of registers, and 0 where
/// there is none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// The register it writes.
    pub out: u8,
    /// Each operand it reads that its encoding names, but a lane mask.
    pub ins: [u8; 4],
    /// The source fields of its encoding it uses, a lane mask one of them.
    pub srcs: u8,
    /// The register that holds what it moves to or from memory.
    pub data: u8,
    /// The bytes of memory it reads or writes in each lane.
    pub mem: u8,
    pub flags: u16,
}

/// It reads memory into a register.
pub const LOAD: u16 = 1 << 0;
/// It writes memory and no register.
pub const STORE: u16 = 1 << 1;
/// It reads memory and writes it in one step.
pub const ATOMIC: u16 = 1 << 2;
/// It is in the transcendental subgroup.
pub const TRANS: u16 = 1 << 3;
/// It writes EXEC beside its destination.
pub const EXEC: u16 = 1 << 4;
/// It reads a lane mask its encoding names.
pub const MASK: u16 = 1 << 5;
/// It multiplies matrices, whose registers AMD counts for a wave of 32 lanes.
pub const MATRIX: u16 = 1 << 6;
pub const BRANCH: u16 = 1 << 7;
pub const CONDITIONAL: u16 = 1 << 8;
pub const TERMINATOR: u16 = 1 << 9;

macro_rules! isa {
    ($($enc:ident { $(
        $code:ident = $value:literal, $op:ident, $name:literal,
        $out:literal [$($in:literal)*] $srcs:literal $data:literal $mem:literal $flags:expr;
    )* })*) => {
        $($(pub const $code: u32 = $value;)*)*

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Op { $($($op,)*)* }

        #[allow(non_camel_case_types)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Enc { $($enc,)* }

        impl Enc {
            pub const ALL: &[Self] = &[$(Self::$enc,)*];

            pub fn table(self) -> &'static [(u32, Op)] {
                match self { $(Self::$enc => $enc,)* }
            }
        }

        const HOMES: &[(Enc, u32)] = &[$($((Enc::$enc, $value),)*)*];
        const SHAPES: &[Shape] = &[$($(Shape {
            out: $out, ins: [$($in),*], srcs: $srcs, data: $data, mem: $mem, flags: $flags,
        },)*)*];

        impl Op {
            pub fn name(self) -> &'static str {
                match self { $($(Op::$op => $name,)*)* }
            }

            #[inline]
            pub fn enc(self) -> Enc {
                HOMES[self as usize].0
            }

            #[inline]
            pub fn code(self) -> u32 {
                HOMES[self as usize].1
            }

            #[inline]
            pub fn shape(self) -> Shape {
                SHAPES[self as usize]
            }
        }

        $(pub const $enc: &[(u32, Op)] = &[$(($code, Op::$op),)*];)*
    };
}
