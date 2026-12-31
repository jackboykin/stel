use stel_vk_defs::{
    ComponentName, FormatDesc, VK_FORMAT_A2B10G10R10_SNORM_PACK32,
    VK_FORMAT_A2B10G10R10_SSCALED_PACK32, VK_FORMAT_A2B10G10R10_UINT_PACK32,
    VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_A2B10G10R10_USCALED_PACK32,
    VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_B10G11R11_UFLOAT_PACK32, VK_FORMAT_D16_UNORM,
    VK_FORMAT_D32_SFLOAT, VK_FORMAT_D32_SFLOAT_S8_UINT, VK_FORMAT_R4G4B4A4_UNORM_PACK16,
    VK_FORMAT_R5G5B5A1_UNORM_PACK16, VK_FORMAT_R5G6B5_UNORM_PACK16, VK_FORMAT_R8_SINT,
    VK_FORMAT_R8_SNORM, VK_FORMAT_R8_UINT, VK_FORMAT_R8_UNORM, VK_FORMAT_R8G8_SINT,
    VK_FORMAT_R8G8_SNORM, VK_FORMAT_R8G8_UINT, VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8G8B8_UNORM,
    VK_FORMAT_R8G8B8A8_SINT, VK_FORMAT_R8G8B8A8_SNORM, VK_FORMAT_R8G8B8A8_SRGB,
    VK_FORMAT_R8G8B8A8_UINT, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16_SFLOAT, VK_FORMAT_R16_SINT,
    VK_FORMAT_R16_UINT, VK_FORMAT_R16_UNORM, VK_FORMAT_R16G16_SFLOAT, VK_FORMAT_R16G16_SINT,
    VK_FORMAT_R16G16_UINT, VK_FORMAT_R16G16_UNORM, VK_FORMAT_R16G16B16_UNORM,
    VK_FORMAT_R16G16B16A16_SFLOAT, VK_FORMAT_R16G16B16A16_SINT, VK_FORMAT_R16G16B16A16_UINT,
    VK_FORMAT_R16G16B16A16_UNORM, VK_FORMAT_R32_SFLOAT, VK_FORMAT_R32_SINT, VK_FORMAT_R32_UINT,
    VK_FORMAT_R32G32_SFLOAT, VK_FORMAT_R32G32_SINT, VK_FORMAT_R32G32_UINT,
    VK_FORMAT_R32G32B32_UINT, VK_FORMAT_R32G32B32A32_SFLOAT, VK_FORMAT_R32G32B32A32_SINT,
    VK_FORMAT_R32G32B32A32_UINT, VK_FORMAT_S8_UINT, VkFormat, format_desc,
};

use crate::gl_defs::{
    GL_ALPHA, GL_ALPHA8_EXT, GL_BGRA_EXT, GL_BGRA8_EXT, GL_BYTE, GL_DEPTH_COMPONENT,
    GL_DEPTH_COMPONENT16, GL_DEPTH_COMPONENT24, GL_DEPTH_COMPONENT32F, GL_DEPTH_STENCIL,
    GL_DEPTH24_STENCIL8, GL_DEPTH32F_STENCIL8, GL_FLOAT, GL_HALF_FLOAT, GL_HALF_FLOAT_OES, GL_INT,
    GL_INT_2_10_10_10_REV, GL_LUMINANCE, GL_LUMINANCE_ALPHA, GL_LUMINANCE8_ALPHA8_EXT,
    GL_LUMINANCE8_EXT, GL_R8, GL_R8_SNORM, GL_R8I, GL_R8UI, GL_R11F_G11F_B10F, GL_R16_EXT, GL_R16F,
    GL_R16I, GL_R16UI, GL_R32F, GL_R32I, GL_R32UI, GL_RED, GL_RED_INTEGER, GL_RG, GL_RG_INTEGER,
    GL_RG8, GL_RG8_SNORM, GL_RG8I, GL_RG8UI, GL_RG16_EXT, GL_RG16F, GL_RG16I, GL_RG16UI, GL_RG32F,
    GL_RG32I, GL_RG32UI, GL_RGB, GL_RGB_INTEGER, GL_RGB5_A1, GL_RGB8, GL_RGB8_SNORM, GL_RGB8I,
    GL_RGB8UI, GL_RGB10_A2, GL_RGB10_A2UI, GL_RGB16F, GL_RGB16I, GL_RGB16UI, GL_RGB32F, GL_RGB32I,
    GL_RGB32UI, GL_RGB565, GL_RGBA, GL_RGBA_INTEGER, GL_RGBA4, GL_RGBA8, GL_RGBA8_SNORM, GL_RGBA8I,
    GL_RGBA8UI, GL_RGBA16_EXT, GL_RGBA16F, GL_RGBA16I, GL_RGBA16UI, GL_RGBA32F, GL_RGBA32I,
    GL_RGBA32UI, GL_SHORT, GL_SRGB8, GL_SRGB8_ALPHA8, GL_STENCIL_INDEX, GL_STENCIL_INDEX8,
    GL_UNSIGNED_BYTE, GL_UNSIGNED_INT, GL_UNSIGNED_INT_2_10_10_10_REV,
    GL_UNSIGNED_INT_10F_11F_11F_REV, GL_UNSIGNED_SHORT, GL_UNSIGNED_SHORT_4_4_4_4,
    GL_UNSIGNED_SHORT_5_5_5_1, GL_UNSIGNED_SHORT_5_6_5,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Swizzle {
    Plain,
    Opaque,
    Alpha,
    Luminance,
    LuminanceAlpha,
}

pub(crate) struct Fmt {
    pub gl: u32,
    pub base: u32,
    pub vk: VkFormat,
    pub swizzle: Swizzle,
}

macro_rules! formats {
    ($($gl:ident $base:ident $vk:ident $swizzle:ident;)*) => {
        static FORMATS: &[Fmt] = &[$(Fmt { gl: $gl, base: $base, vk: $vk, swizzle: Swizzle::$swizzle },)*];
    };
}

formats! {
    GL_R8 GL_RED VK_FORMAT_R8_UNORM Plain;
    GL_RG8 GL_RG VK_FORMAT_R8G8_UNORM Plain;
    GL_RGB8 GL_RGB VK_FORMAT_R8G8B8A8_UNORM Opaque;
    GL_RGBA8 GL_RGBA VK_FORMAT_R8G8B8A8_UNORM Plain;
    GL_BGRA8_EXT GL_BGRA_EXT VK_FORMAT_B8G8R8A8_UNORM Plain;
    GL_RGB565 GL_RGB VK_FORMAT_R5G6B5_UNORM_PACK16 Plain;
    GL_RGBA4 GL_RGBA VK_FORMAT_R8G8B8A8_UNORM Plain;
    GL_RGB5_A1 GL_RGBA VK_FORMAT_R8G8B8A8_UNORM Plain;
    GL_RGB10_A2 GL_RGBA VK_FORMAT_A2B10G10R10_UNORM_PACK32 Plain;
    GL_RGB10_A2UI GL_RGBA_INTEGER VK_FORMAT_A2B10G10R10_UINT_PACK32 Plain;
    GL_SRGB8 GL_RGB VK_FORMAT_R8G8B8A8_SRGB Opaque;
    GL_SRGB8_ALPHA8 GL_RGBA VK_FORMAT_R8G8B8A8_SRGB Plain;
    GL_ALPHA8_EXT GL_ALPHA VK_FORMAT_R8_UNORM Alpha;
    GL_LUMINANCE8_EXT GL_LUMINANCE VK_FORMAT_R8_UNORM Luminance;
    GL_LUMINANCE8_ALPHA8_EXT GL_LUMINANCE_ALPHA VK_FORMAT_R8G8_UNORM LuminanceAlpha;
    GL_R8_SNORM GL_RED VK_FORMAT_R8_SNORM Plain;
    GL_RG8_SNORM GL_RG VK_FORMAT_R8G8_SNORM Plain;
    GL_RGB8_SNORM GL_RGB VK_FORMAT_R8G8B8A8_SNORM Opaque;
    GL_RGBA8_SNORM GL_RGBA VK_FORMAT_R8G8B8A8_SNORM Plain;
    GL_R16_EXT GL_RED VK_FORMAT_R16_UNORM Plain;
    GL_RG16_EXT GL_RG VK_FORMAT_R16G16_UNORM Plain;
    GL_RGBA16_EXT GL_RGBA VK_FORMAT_R16G16B16A16_UNORM Plain;
    GL_R16F GL_RED VK_FORMAT_R16_SFLOAT Plain;
    GL_RG16F GL_RG VK_FORMAT_R16G16_SFLOAT Plain;
    GL_RGB16F GL_RGB VK_FORMAT_R16G16B16A16_SFLOAT Opaque;
    GL_RGBA16F GL_RGBA VK_FORMAT_R16G16B16A16_SFLOAT Plain;
    GL_R32F GL_RED VK_FORMAT_R32_SFLOAT Plain;
    GL_RG32F GL_RG VK_FORMAT_R32G32_SFLOAT Plain;
    GL_RGB32F GL_RGB VK_FORMAT_R32G32B32A32_SFLOAT Opaque;
    GL_RGBA32F GL_RGBA VK_FORMAT_R32G32B32A32_SFLOAT Plain;
    GL_R11F_G11F_B10F GL_RGB VK_FORMAT_B10G11R11_UFLOAT_PACK32 Plain;
    GL_R8I GL_RED_INTEGER VK_FORMAT_R8_SINT Plain;
    GL_R8UI GL_RED_INTEGER VK_FORMAT_R8_UINT Plain;
    GL_R16I GL_RED_INTEGER VK_FORMAT_R16_SINT Plain;
    GL_R16UI GL_RED_INTEGER VK_FORMAT_R16_UINT Plain;
    GL_R32I GL_RED_INTEGER VK_FORMAT_R32_SINT Plain;
    GL_R32UI GL_RED_INTEGER VK_FORMAT_R32_UINT Plain;
    GL_RG8I GL_RG_INTEGER VK_FORMAT_R8G8_SINT Plain;
    GL_RG8UI GL_RG_INTEGER VK_FORMAT_R8G8_UINT Plain;
    GL_RG16I GL_RG_INTEGER VK_FORMAT_R16G16_SINT Plain;
    GL_RG16UI GL_RG_INTEGER VK_FORMAT_R16G16_UINT Plain;
    GL_RG32I GL_RG_INTEGER VK_FORMAT_R32G32_SINT Plain;
    GL_RG32UI GL_RG_INTEGER VK_FORMAT_R32G32_UINT Plain;
    GL_RGB8I GL_RGB_INTEGER VK_FORMAT_R8G8B8A8_SINT Opaque;
    GL_RGB8UI GL_RGB_INTEGER VK_FORMAT_R8G8B8A8_UINT Opaque;
    GL_RGB16I GL_RGB_INTEGER VK_FORMAT_R16G16B16A16_SINT Opaque;
    GL_RGB16UI GL_RGB_INTEGER VK_FORMAT_R16G16B16A16_UINT Opaque;
    GL_RGB32I GL_RGB_INTEGER VK_FORMAT_R32G32B32A32_SINT Opaque;
    GL_RGB32UI GL_RGB_INTEGER VK_FORMAT_R32G32B32A32_UINT Opaque;
    GL_RGBA8I GL_RGBA_INTEGER VK_FORMAT_R8G8B8A8_SINT Plain;
    GL_RGBA8UI GL_RGBA_INTEGER VK_FORMAT_R8G8B8A8_UINT Plain;
    GL_RGBA16I GL_RGBA_INTEGER VK_FORMAT_R16G16B16A16_SINT Plain;
    GL_RGBA16UI GL_RGBA_INTEGER VK_FORMAT_R16G16B16A16_UINT Plain;
    GL_RGBA32I GL_RGBA_INTEGER VK_FORMAT_R32G32B32A32_SINT Plain;
    GL_RGBA32UI GL_RGBA_INTEGER VK_FORMAT_R32G32B32A32_UINT Plain;
    GL_DEPTH_COMPONENT16 GL_DEPTH_COMPONENT VK_FORMAT_D16_UNORM Plain;
    GL_DEPTH_COMPONENT24 GL_DEPTH_COMPONENT VK_FORMAT_D32_SFLOAT Plain;
    GL_DEPTH_COMPONENT32F GL_DEPTH_COMPONENT VK_FORMAT_D32_SFLOAT Plain;
    GL_DEPTH24_STENCIL8 GL_DEPTH_STENCIL VK_FORMAT_D32_SFLOAT_S8_UINT Plain;
    GL_DEPTH32F_STENCIL8 GL_DEPTH_STENCIL VK_FORMAT_D32_SFLOAT_S8_UINT Plain;
    GL_STENCIL_INDEX8 GL_STENCIL_INDEX VK_FORMAT_S8_UINT Plain;
}

impl Fmt {
    pub(crate) fn desc(&self) -> &'static FormatDesc {
        format_desc(self.vk).unwrap_or(&stel_vk_defs::FORMATS[0])
    }

    pub(crate) fn is_depth(&self) -> bool {
        matches!(
            self.base,
            GL_DEPTH_COMPONENT | GL_DEPTH_STENCIL | GL_STENCIL_INDEX
        )
    }

    pub(crate) fn is_integer(&self) -> bool {
        whole(self.base)
    }

    pub(crate) fn bits(&self, of: ComponentName) -> u32 {
        if of == ComponentName::A && self.swizzle != Swizzle::Plain {
            return 0;
        }
        let found = self.desc().components.iter().find(|c| c.name == of);
        found.and_then(|c| c.bits).map_or(0, u32::from)
    }
}

fn whole(base: u32) -> bool {
    matches!(
        base,
        GL_RED_INTEGER | GL_RG_INTEGER | GL_RGB_INTEGER | GL_RGBA_INTEGER
    )
}

pub(crate) fn sized(gl: u32) -> Option<&'static Fmt> {
    FORMATS.iter().find(|f| f.gl == gl)
}

pub(crate) fn asked(internal: u32, format: u32, ty: u32) -> Option<&'static Fmt> {
    if let Some(f) = sized(internal) {
        return Some(f);
    }
    if internal != format && !(internal == GL_RGBA && format == GL_BGRA_EXT) {
        return None;
    }
    sized(match (format, ty) {
        (GL_RGB, GL_UNSIGNED_SHORT_5_6_5) => GL_RGB565,
        (GL_RGBA, GL_UNSIGNED_SHORT_4_4_4_4) => GL_RGBA4,
        (GL_RGBA, GL_UNSIGNED_SHORT_5_5_5_1) => GL_RGB5_A1,
        (GL_RGBA, GL_UNSIGNED_INT_2_10_10_10_REV) => GL_RGB10_A2,
        (GL_RGBA, GL_HALF_FLOAT_OES | GL_HALF_FLOAT) => GL_RGBA16F,
        (GL_RGBA, GL_FLOAT) => GL_RGBA32F,
        (GL_RGB, GL_HALF_FLOAT_OES | GL_HALF_FLOAT) => GL_RGB16F,
        (GL_RGB, GL_FLOAT) => GL_RGB32F,
        (GL_RGB, _) => GL_RGB8,
        (GL_RGBA, _) => GL_RGBA8,
        (GL_BGRA_EXT, _) => GL_BGRA8_EXT,
        (GL_ALPHA, _) => GL_ALPHA8_EXT,
        (GL_LUMINANCE, _) => GL_LUMINANCE8_EXT,
        (GL_LUMINANCE_ALPHA, _) => GL_LUMINANCE8_ALPHA8_EXT,
        (GL_RED, _) => GL_R8,
        (GL_RG, _) => GL_RG8,
        (GL_DEPTH_COMPONENT, GL_UNSIGNED_SHORT) => GL_DEPTH_COMPONENT16,
        (GL_DEPTH_COMPONENT, _) => GL_DEPTH_COMPONENT24,
        (GL_DEPTH_STENCIL, _) => GL_DEPTH24_STENCIL8,
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Normalized,
    Scaled,
    Whole,
}

pub(crate) fn plain(n: usize, ty: u32, kind: Kind) -> Option<VkFormat> {
    let of = |by_count: [VkFormat; 4]| by_count.get(n - 1).copied();
    // vk.xml numbers the formats of one layout in a run: unorm, snorm,
    // uscaled, sscaled, uint, sint and float, and for 32 bits uint, sint and
    // float.
    let bytes = of([
        VK_FORMAT_R8_UNORM,
        VK_FORMAT_R8G8_UNORM,
        VK_FORMAT_R8G8B8_UNORM,
        VK_FORMAT_R8G8B8A8_UNORM,
    ])?;
    let halves = of([
        VK_FORMAT_R16_UNORM,
        VK_FORMAT_R16G16_UNORM,
        VK_FORMAT_R16G16B16_UNORM,
        VK_FORMAT_R16G16B16A16_UNORM,
    ])?;
    let words = of([
        VK_FORMAT_R32_UINT,
        VK_FORMAT_R32G32_UINT,
        VK_FORMAT_R32G32B32_UINT,
        VK_FORMAT_R32G32B32A32_UINT,
    ])?;
    let run = match kind {
        Kind::Normalized => 0,
        Kind::Scaled => 2,
        Kind::Whole => 4,
    };
    Some(match ty {
        GL_UNSIGNED_BYTE => bytes + run,
        GL_BYTE => bytes + run + 1,
        GL_UNSIGNED_SHORT => halves + run,
        GL_SHORT => halves + run + 1,
        GL_HALF_FLOAT | GL_HALF_FLOAT_OES if kind != Kind::Whole => halves + 6,
        GL_UNSIGNED_INT if kind == Kind::Whole => words,
        GL_INT if kind == Kind::Whole => words + 1,
        GL_FLOAT if kind != Kind::Whole => words + 2,
        _ => return None,
    })
}

pub(crate) fn client(format: u32, ty: u32) -> Option<&'static FormatDesc> {
    let kind = if whole(format) {
        Kind::Whole
    } else {
        Kind::Normalized
    };
    let n = match format {
        GL_RED | GL_RED_INTEGER | GL_ALPHA | GL_LUMINANCE | GL_DEPTH_COMPONENT => 1,
        GL_RG | GL_RG_INTEGER | GL_LUMINANCE_ALPHA => 2,
        GL_RGB | GL_RGB_INTEGER => 3,
        GL_RGBA | GL_RGBA_INTEGER => 4,
        GL_BGRA_EXT if ty == GL_UNSIGNED_BYTE => return format_desc(VK_FORMAT_B8G8R8A8_UNORM),
        _ => return None,
    };
    format_desc(match (ty, kind) {
        (GL_UNSIGNED_SHORT_5_6_5, _) => VK_FORMAT_R5G6B5_UNORM_PACK16,
        (GL_UNSIGNED_SHORT_4_4_4_4, _) => VK_FORMAT_R4G4B4A4_UNORM_PACK16,
        (GL_UNSIGNED_SHORT_5_5_5_1, _) => VK_FORMAT_R5G5B5A1_UNORM_PACK16,
        (GL_UNSIGNED_INT_2_10_10_10_REV, Kind::Whole) => VK_FORMAT_A2B10G10R10_UINT_PACK32,
        (GL_UNSIGNED_INT_2_10_10_10_REV, _) => VK_FORMAT_A2B10G10R10_UNORM_PACK32,
        (GL_UNSIGNED_INT_10F_11F_11F_REV, _) => VK_FORMAT_B10G11R11_UFLOAT_PACK32,
        _ => plain(n, ty, kind)?,
    })
}

pub(crate) fn fetched(n: usize, ty: u32, kind: Kind) -> Option<VkFormat> {
    Some(match (ty, kind) {
        (GL_UNSIGNED_INT_2_10_10_10_REV, Kind::Normalized) => VK_FORMAT_A2B10G10R10_UNORM_PACK32,
        (GL_INT_2_10_10_10_REV, Kind::Normalized) => VK_FORMAT_A2B10G10R10_SNORM_PACK32,
        (GL_UNSIGNED_INT_2_10_10_10_REV, Kind::Scaled) => VK_FORMAT_A2B10G10R10_USCALED_PACK32,
        (GL_INT_2_10_10_10_REV, Kind::Scaled) => VK_FORMAT_A2B10G10R10_SSCALED_PACK32,
        _ => return plain(n, ty, kind),
    })
}

#[cfg(test)]
mod tests {
    use stel_vk_defs::ComponentName::{A, B, G, R};
    use stel_vk_defs::NumericFormat::{Sfloat, Sint, Snorm, Sscaled, Uint, Unorm, Uscaled};
    use stel_vk_defs::{Component, NumericFormat};

    use super::*;

    fn check(ty: u32, bits: u8, numbers: [Option<NumericFormat>; 3]) {
        for (kind, number) in [Kind::Normalized, Kind::Scaled, Kind::Whole]
            .into_iter()
            .zip(numbers)
        {
            for n in 1..=4 {
                let found = plain(n, ty, kind).and_then(format_desc);
                assert_eq!(found.is_some(), number.is_some(), "{ty:#x} {kind:?} {n}");
                let Some(d) = found else { continue };
                let names: Vec<_> = d.components.iter().map(|c| c.name).collect();
                assert_eq!(names, [R, G, B, A][..n], "{}", d.name);
                let like = |c: &Component| c.bits == Some(bits) && Some(c.numeric_format) == number;
                assert!(d.components.iter().all(like), "{}", d.name);
            }
        }
    }

    #[test]
    fn plain_components_are_the_registry_s() {
        for (ty, bits) in [(GL_UNSIGNED_BYTE, 8), (GL_UNSIGNED_SHORT, 16)] {
            check(ty, bits, [Some(Unorm), Some(Uscaled), Some(Uint)]);
        }
        for (ty, bits) in [(GL_BYTE, 8), (GL_SHORT, 16)] {
            check(ty, bits, [Some(Snorm), Some(Sscaled), Some(Sint)]);
        }
        for (ty, bits) in [(GL_HALF_FLOAT, 16), (GL_FLOAT, 32)] {
            check(ty, bits, [Some(Sfloat), Some(Sfloat), None]);
        }
        check(GL_UNSIGNED_INT, 32, [None, None, Some(Uint)]);
        check(GL_INT, 32, [None, None, Some(Sint)]);
    }
}
