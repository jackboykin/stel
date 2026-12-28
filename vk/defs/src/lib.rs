//! Vulkan's own types, enumerants and commands, as the headers lay them out,
//! and every format as vk.xml describes it: what the driver and the programs
//! that check it through the loader share.

#![no_std]

/// # Safety
/// Every bit of `Self` may validly be zero.
pub unsafe trait Zeroed: Copy {}

pub fn zeroed<T: Zeroed>() -> T {
    // SAFETY: `T: Zeroed` guarantees all-zero is a valid bit pattern.
    unsafe { core::mem::zeroed() }
}

macro_rules! zeroed_scalars {
    ($($ty:ty)*) => {
        // SAFETY: zero is a value of every scalar.
        $(unsafe impl Zeroed for $ty {})*
    };
}
zeroed_scalars!(u8 u16 u32 u64 i8 i16 i32 i64 usize f32 f64);
// SAFETY: null is valid for raw pointers.
unsafe impl<T: ?Sized> Zeroed for *const T {}
// SAFETY: null is valid for raw pointers.
unsafe impl<T: ?Sized> Zeroed for *mut T {}
// SAFETY: an array of all-zero `Zeroed` elements is valid.
unsafe impl<T: Zeroed, const N: usize> Zeroed for [T; N] {}

/// # Safety
/// `Self` starts like `VkBaseOutStructure`, its `sType` being `TYPE`.
pub unsafe trait Chained: Zeroed {
    const TYPE: VkStructureType;
}

pub fn headed<T: Chained>() -> T {
    let mut t = zeroed::<T>();
    // SAFETY: `T: Chained` starts with its `sType`.
    unsafe { (&raw mut t).cast::<VkStructureType>().write(T::TYPE) };
    t
}

macro_rules! layouts {
    ($($kind:tt $name:ident $size:literal $(as $type:literal)? $(+ $derive:ident)? {
        $($field:ident: $ty:ty = $at:literal,)*
    })*) => {$(
        #[repr(C)]
        #[derive(Clone, Copy $(, $derive)?)]
        pub $kind $name { $(pub $field: $ty,)* }
        // SAFETY: every field is `Zeroed`, checked below.
        unsafe impl $crate::Zeroed for $name {}
        const _: () = {
            const fn is_zeroed<T: $crate::Zeroed>() {}
            assert!(size_of::<$name>() == $size);
            $(
                is_zeroed::<$ty>();
                assert!(core::mem::offset_of!($name, $field) == $at);
            )*
        };
        $(
            // SAFETY: vk.xml gives it a header, and this value for its `sType`.
            unsafe impl $crate::Chained for $name {
                const TYPE: VkStructureType = $type;
            }
        )?
    )*};
}

macro_rules! flags {
    ($($name:ident $size:literal {
        $($field:ident $with:ident $at:literal $($width:literal)?,)*
    })*) => {$(
        #[repr(C)]
        #[derive(Clone, Copy, Default)]
        pub struct $name {
            pub bits0: u32,
        }
        // SAFETY: its field is `Zeroed`.
        unsafe impl $crate::Zeroed for $name {}
        const _: () = assert!(size_of::<$name>() == $size);
        impl $name {
            $(flags!(field $field $with $at $($width)?);)*
        }
    )*};
    (field $field:ident $with:ident $at:literal) => {
        pub const fn $field(&self) -> bool {
            self.bits0 >> $at & 1 != 0
        }
        pub const fn $with(mut self, value: bool) -> Self {
            self.bits0 = self.bits0 & !(1 << $at) | (value as u32) << $at;
            self
        }
    };
    (field $field:ident $with:ident $at:literal $width:literal) => {
        pub const fn $field(&self) -> u32 {
            self.bits0 >> $at & ((1 << $width) - 1)
        }
        pub const fn $with(mut self, value: u32) -> Self {
            let mask = (1 << $width) - 1;
            self.bits0 = self.bits0 & !(mask << $at) | (value & mask) << $at;
            self
        }
    };
}

macro_rules! commands {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        $(pub type $name = unsafe extern "system" fn($($arg: $ty),*) $(-> $ret)?;)*
    };
}

#[rustfmt::skip]
mod defs;

pub use defs::*;

/// The commands a version or extension (`by`) brings, needed once
/// `depends` holds as well (vk.xml's expression: `,` is or, `+` is and;
/// empty when unconditional). Device commands are those whose first
/// parameter is a device, queue or command buffer.
pub struct Require {
    pub by: &'static str,
    pub depends: &'static str,
    pub instance: &'static [&'static str],
    pub device: &'static [&'static str],
}

/// What a mandate waits on: an extension offered, or a feature.
pub enum Term {
    Extension(&'static str),
    Feature(Feature),
}

/// A feature `by` (a version or an extension) makes mandatory: one of
/// `any`, once one of `when` holds, or always when `when` is empty.
pub struct Mandate {
    pub by: &'static str,
    pub when: &'static [Term],
    pub any: &'static [Feature],
}

/// A format as vk.xml's `<formats>` describes it. `block_size` is the
/// bytes of one texel block, which holds `texels_per_block` texels over
/// `block_extent` (width, height, depth; 1, 1, 1 when not compressed).
/// `packed` is the bits of the word a packed format's components share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatDesc {
    pub format: VkFormat,
    pub name: &'static str,
    pub class: &'static str,
    pub block_size: u8,
    pub texels_per_block: u8,
    pub block_extent: [u8; 3],
    pub packed: Option<u8>,
    pub compressed: Option<Compression>,
    pub chroma: Option<Chroma>,
    pub components: &'static [Component],
    pub planes: &'static [Plane],
}

/// One component, in the order vk.xml lists them: a packed format's from
/// the most significant bits down, any other's in memory order. `bits` is
/// `None` for a compressed format; `plane` is the plane that holds it in
/// a multi-planar format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    pub name: ComponentName,
    pub bits: Option<u8>,
    pub numeric_format: NumericFormat,
    pub plane: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentName {
    R,
    G,
    B,
    A,
    D,
    S,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumericFormat {
    Unorm,
    Snorm,
    Uscaled,
    Sscaled,
    Uint,
    Sint,
    Ufloat,
    Sfloat,
    Srgb,
    Sfixed5,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Bc,
    Etc2,
    Eac,
    AstcLdr,
    AstcHdr,
    Pvrtc,
}

/// Chroma subsampling: 4:2:0, 4:2:2 or 4:4:4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chroma {
    C420,
    C422,
    C444,
}

/// A plane of a multi-planar format: its extent is the image's divided
/// by the divisors, and its texels are laid out as `compatible`'s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plane {
    pub index: u8,
    pub width_divisor: u8,
    pub height_divisor: u8,
    pub compatible: VkFormat,
}

pub fn format_desc(f: VkFormat) -> Option<&'static FormatDesc> {
    FORMATS
        .binary_search_by_key(&f, |d| d.format)
        .ok()
        .map(|i| &FORMATS[i])
}
