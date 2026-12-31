//! The depth and stencil tests, blending, and the texels of the bound targets,
//! by the registers that say how. One sample.

use alloc::format;

use stel_core::gc::v12_0_surface::{Dim, Layout, Surface, Tiling, layout};
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::reg::Reg;

use crate::cp::Regs;
use crate::image::{Format, Number, Typed, compares, tiling};
use crate::{SimError, Space};

fn unsupported(what: alloc::string::String) -> SimError {
    SimError::Unsupported(what)
}

struct Plane {
    va: u64,
    layout: Layout,
    level: u32,
    layer: u32,
}

impl Plane {
    fn of(va: u64, surface: Surface, level: u32, layer: u32) -> Result<Self, SimError> {
        let layout = layout(surface);
        Ok(Self {
            va,
            layout: layout.ok_or_else(|| unsupported(format!("a target of {surface:?}")))?,
            level,
            layer,
        })
    }

    fn at(&self, [x, y]: [u32; 2]) -> Option<u64> {
        let at = self.layout.texel(self.level, self.layer, x, y, 0)?;
        Some(self.va + at)
    }
}

#[derive(Clone, Copy)]
struct Equation {
    op: u32,
    src: u32,
    dst: u32,
}

pub(crate) struct Color {
    plane: Plane,
    texel: Typed,
    mask: u32,
    blend: Option<[Equation; 2]>,
    opaque: bool,
    constant: [f32; 4],
}

impl Color {
    pub(crate) fn of(regs: &Regs, i: u8, layer: u32) -> Result<Option<Self>, SimError> {
        let get = |reg: Reg| reg.nth(i).map_or(0, |reg| regs.get(reg));
        let info = get(r::CB_COLOR0_INFO);
        let format = r::CB_COLOR0_INFO_FORMAT.get(info);
        let mask = regs.get(r::CB_TARGET_MASK) & regs.get(r::CB_SHADER_MASK);
        let mask = mask >> (4 * i) & 0xf;
        let control = regs.get(r::CB_COLOR_CONTROL);
        let off = r::CB_COLOR_CONTROL_MODE.get(control) == e::CB_DISABLE;
        if format == e::COLOR_INVALID || mask == 0 || off {
            return Ok(None);
        }
        if r::CB_COLOR_CONTROL_ROP3.get(control) != e::ROP3_COPY {
            return Err(unsupported("a logic op".into()));
        }
        let attrib = get(r::CB_COLOR0_ATTRIB);
        if r::CB_COLOR0_ATTRIB_NUM_FRAGMENTS.get(attrib) != 0 {
            return Err(unsupported("a target of more samples than one".into()));
        }
        let format = encoding(format, r::CB_COLOR0_INFO_NUMBER_TYPE.get(info))?;
        let (attrib2, attrib3) = (get(r::CB_COLOR0_ATTRIB2), get(r::CB_COLOR0_ATTRIB3));
        let view = get(r::CB_COLOR0_VIEW);
        let surface = Surface {
            tiling: tiling(r::CB_COLOR0_ATTRIB3_COLOR_SW_MODE.get(attrib3))?,
            dim: match r::CB_COLOR0_ATTRIB3_RESOURCE_TYPE.get(attrib3) {
                e::ADDR_RSRC_TEX_1D => Dim::D1,
                e::ADDR_RSRC_TEX_2D => Dim::D2,
                _ => Dim::D3,
            },
            bpe: format.bytes() as u32,
            samples: 1,
            width: r::CB_COLOR0_ATTRIB2_MIP0_WIDTH.get(attrib2) + 1,
            height: r::CB_COLOR0_ATTRIB2_MIP0_HEIGHT.get(attrib2) + 1,
            layers: r::CB_COLOR0_ATTRIB3_MIP0_DEPTH.get(attrib3) + 1,
            levels: r::CB_COLOR0_ATTRIB3_MAX_MIP.get(attrib3) + 1,
        };
        let va = u64::from(get(r::CB_COLOR0_BASE)) << 8
            | u64::from(r::CB_COLOR0_BASE_EXT_BASE_256B.get(get(r::CB_COLOR0_BASE_EXT))) << 40;
        let level = r::CB_COLOR0_VIEW2_MIP_LEVEL.get(get(r::CB_COLOR0_VIEW2));
        let layer = r::CB_COLOR0_VIEW_SLICE_START.get(view) + layer;
        if layer > r::CB_COLOR0_VIEW_SLICE_MAX.get(view) {
            return Ok(None);
        }
        let blend = get(r::CB_BLEND0_CONTROL);
        let on = r::CB_BLEND0_CONTROL_ENABLE.get(blend) != 0;
        let color = Equation {
            op: r::CB_BLEND0_CONTROL_COLOR_COMB_FCN.get(blend),
            src: r::CB_BLEND0_CONTROL_COLOR_SRCBLEND.get(blend),
            dst: r::CB_BLEND0_CONTROL_COLOR_DESTBLEND.get(blend),
        };
        let alpha = match r::CB_BLEND0_CONTROL_SEPARATE_ALPHA_BLEND.get(blend) {
            0 => color,
            _ => Equation {
                op: r::CB_BLEND0_CONTROL_ALPHA_COMB_FCN.get(blend),
                src: r::CB_BLEND0_CONTROL_ALPHA_SRCBLEND.get(blend),
                dst: r::CB_BLEND0_CONTROL_ALPHA_DESTBLEND.get(blend),
            },
        };
        let constant = [
            r::CB_BLEND_RED,
            r::CB_BLEND_GREEN,
            r::CB_BLEND_BLUE,
            r::CB_BLEND_ALPHA,
        ];
        Ok(Some(Self {
            plane: Plane::of(va, surface, level, layer)?,
            texel: Typed {
                format,
                sel: swapped(format, r::CB_COLOR0_INFO_COMP_SWAP.get(info)),
            },
            mask,
            blend: (on && !format.is_integer()).then_some([color, alpha]),
            opaque: r::CB_COLOR0_ATTRIB_FORCE_DST_ALPHA_1.get(attrib) != 0,
            constant: constant.map(|reg| f32::from_bits(regs.get(reg))),
        }))
    }

    pub(crate) fn write(
        &self,
        at: [u32; 2],
        src: [u32; 4],
        other: [u32; 4],
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let Some(va) = self.plane.at(at) else {
            return Ok(());
        };
        let mut bytes = [0u8; 16];
        let bytes = &mut bytes[..self.texel.format.bytes()];
        mem.read(va, bytes)?;
        let old = self.texel.load(bytes);
        let mut new = src;
        if let Some(of) = &self.blend {
            let clamped = |c: [u32; 4]| c.map(|c| self.clamped(f32::from_bits(c)));
            let mut dst = clamped(old);
            if self.opaque {
                dst[3] = 1.0;
            }
            let given = Blended {
                src: clamped(src),
                other: clamped(other),
                dst,
                constant: self.constant.map(|c| self.clamped(c)),
            };
            new = core::array::from_fn(|c| given.by(of[usize::from(c == 3)], c).to_bits());
        }
        let kept = |c: usize| self.mask >> c & 1 == 0;
        let texel = core::array::from_fn(|c| if kept(c) { old[c] } else { new[c] });
        self.texel.store(texel, bytes);
        mem.write(va, bytes)
    }

    fn clamped(&self, c: f32) -> f32 {
        match self.texel.format.number {
            Number::Unorm | Number::Srgb => c.clamp(0.0, 1.0),
            Number::Snorm => c.clamp(-1.0, 1.0),
            _ => c,
        }
    }
}

struct Blended {
    src: [f32; 4],
    other: [f32; 4],
    dst: [f32; 4],
    constant: [f32; 4],
}

impl Blended {
    fn factor(&self, f: u32, c: usize) -> f32 {
        let less = |x: f32| 1.0 - x;
        match f {
            e::BLEND_ZERO => 0.0,
            e::BLEND_SRC_COLOR => self.src[c],
            e::BLEND_ONE_MINUS_SRC_COLOR => less(self.src[c]),
            e::BLEND_SRC_ALPHA => self.src[3],
            e::BLEND_ONE_MINUS_SRC_ALPHA => less(self.src[3]),
            e::BLEND_DST_ALPHA => self.dst[3],
            e::BLEND_ONE_MINUS_DST_ALPHA => less(self.dst[3]),
            e::BLEND_DST_COLOR => self.dst[c],
            e::BLEND_ONE_MINUS_DST_COLOR => less(self.dst[c]),
            e::BLEND_SRC_ALPHA_SATURATE if c == 3 => 1.0,
            e::BLEND_SRC_ALPHA_SATURATE => self.src[3].min(less(self.dst[3])),
            e::BLEND_CONSTANT_COLOR => self.constant[c],
            e::BLEND_ONE_MINUS_CONSTANT_COLOR => less(self.constant[c]),
            e::BLEND_CONSTANT_ALPHA => self.constant[3],
            e::BLEND_ONE_MINUS_CONSTANT_ALPHA => less(self.constant[3]),
            e::BLEND_SRC1_COLOR => self.other[c],
            e::BLEND_INV_SRC1_COLOR => less(self.other[c]),
            e::BLEND_SRC1_ALPHA => self.other[3],
            e::BLEND_INV_SRC1_ALPHA => less(self.other[3]),
            _ => 1.0,
        }
    }

    fn by(&self, of: Equation, c: usize) -> f32 {
        let src = self.src[c] * self.factor(of.src, c);
        let dst = self.dst[c] * self.factor(of.dst, c);
        match of.op {
            e::COMB_SRC_MINUS_DST => src - dst,
            e::COMB_DST_MINUS_SRC => dst - src,
            e::COMB_MIN_DST_SRC => self.src[c].min(self.dst[c]),
            e::COMB_MAX_DST_SRC => self.src[c].max(self.dst[c]),
            _ => src + dst,
        }
    }
}

/// Which stored channel each component is, as a descriptor's swizzle says it.
fn swapped(format: Format, swap: u32) -> [u32; 4] {
    const O: u32 = r::SQ_SEL_0;
    const I: u32 = r::SQ_SEL_1;
    const X: u32 = r::SQ_SEL_X;
    const Y: u32 = X + 1;
    const Z: u32 = X + 2;
    const W: u32 = X + 3;
    match (format.channels, swap) {
        (1, e::SWAP_ALT) => [O, X, O, I],
        (1, e::SWAP_STD_REV) => [O, O, X, I],
        (1, e::SWAP_ALT_REV) => [O, O, O, X],
        (1, _) => [X, O, O, I],
        (2, e::SWAP_ALT) => [X, O, O, Y],
        (2, e::SWAP_STD_REV) => [Y, X, O, I],
        (2, e::SWAP_ALT_REV) => [Y, O, O, X],
        (2, _) => [X, Y, O, I],
        (3, e::SWAP_STD_REV) => [Z, Y, X, I],
        (3, _) => [X, Y, Z, I],
        (_, e::SWAP_ALT) => [Z, Y, X, W],
        (_, e::SWAP_STD_REV) => [W, Z, Y, X],
        (_, e::SWAP_ALT_REV) => [Y, Z, W, X],
        _ => [X, Y, Z, W],
    }
}

fn encoding(format: u32, number: u32) -> Result<Format, SimError> {
    let bits = match format {
        e::COLOR_8 => [8, 0, 0, 0],
        e::COLOR_16 => [16, 0, 0, 0],
        e::COLOR_8_8 => [8, 8, 0, 0],
        e::COLOR_32 => [32, 0, 0, 0],
        e::COLOR_16_16 => [16, 16, 0, 0],
        e::COLOR_10_11_11 => [11, 11, 10, 0],
        e::COLOR_2_10_10_10 => [10, 10, 10, 2],
        e::COLOR_10_10_10_2 => [2, 10, 10, 10],
        e::COLOR_8_8_8_8 => [8; 4],
        e::COLOR_32_32 => [32, 32, 0, 0],
        e::COLOR_16_16_16_16 => [16; 4],
        e::COLOR_32_32_32_32 => [32; 4],
        e::COLOR_5_6_5 => [5, 6, 5, 0],
        e::COLOR_1_5_5_5 => [5, 5, 5, 1],
        e::COLOR_5_5_5_1 => [1, 5, 5, 5],
        e::COLOR_4_4_4_4 => [4; 4],
        e::COLOR_5_9_9_9 => [9, 9, 9, 5],
        f => return Err(unsupported(format!("colour format {f}"))),
    };
    let number = match number {
        e::NUMBER_UNORM => Number::Unorm,
        e::NUMBER_SNORM => Number::Snorm,
        e::NUMBER_UINT => Number::Uint,
        e::NUMBER_SINT => Number::Sint,
        e::NUMBER_SRGB => Number::Srgb,
        _ if format == e::COLOR_5_9_9_9 => Number::Shared,
        _ => Number::Float,
    };
    Ok(Format::packed(bits, number))
}

pub(crate) fn exported(format: u32, w: [u32; 4]) -> Result<[u32; 4], SimError> {
    let one = 1f32.to_bits();
    let number = match format {
        e::SPI_SHADER_32_R => return Ok([w[0], 0, 0, one]),
        e::SPI_SHADER_32_GR => return Ok([w[0], w[1], 0, one]),
        e::SPI_SHADER_32_AR => return Ok([w[0], 0, 0, w[1]]),
        e::SPI_SHADER_FP16_ABGR => Number::Float,
        e::SPI_SHADER_UNORM16_ABGR => Number::Unorm,
        e::SPI_SHADER_SNORM16_ABGR => Number::Snorm,
        e::SPI_SHADER_UINT16_ABGR => Number::Uint,
        e::SPI_SHADER_SINT16_ABGR => Number::Sint,
        e::SPI_SHADER_32_ABGR => return Ok(w),
        f => {
            let what = format!("a colour exported in format {f}, which holds none");
            return Err(SimError::Fault(what));
        }
    };
    let halves = [w[0].to_le_bytes(), w[1].to_le_bytes()];
    Ok(Format::packed([16; 4], number).decode(halves.as_flattened(), 0, 0))
}

struct Side {
    compare: u32,
    fail: u32,
    depth_fail: u32,
    pass: u32,
    reference: u32,
    read: u32,
    write: u32,
}

impl Side {
    fn changed(&self, op: u32, old: u32) -> u32 {
        let new = match op {
            e::STENCIL_KEEP => return old,
            e::STENCIL_ZERO => 0,
            e::STENCIL_REPLACE_TEST | e::STENCIL_REPLACE_OP => self.reference,
            e::STENCIL_ADD_CLAMP => (old + 1).min(0xff),
            e::STENCIL_SUB_CLAMP => old.saturating_sub(1),
            e::STENCIL_INVERT => !old,
            e::STENCIL_ADD_WRAP => old + 1,
            _ => old.wrapping_sub(1),
        };
        (old & !self.write | new & self.write) & 0xff
    }
}

pub(crate) struct Deep {
    z: Option<Plane>,
    stencil: Option<Plane>,
    halves: bool,
    writes: bool,
    compare: u32,
    sides: [Side; 2],
}

impl Deep {
    pub(crate) fn of(regs: &Regs, layer: u32) -> Result<Self, SimError> {
        let (info, s_info) = (regs.get(r::DB_Z_INFO), regs.get(r::DB_STENCIL_INFO));
        let control = regs.get(r::DB_DEPTH_CONTROL);
        let format = r::DB_Z_INFO_FORMAT.get(info);
        let on = |field: stel_core::reg::RegField| field.get(control) != 0;
        let has_z = format != e::Z_INVALID && on(r::DB_DEPTH_CONTROL_Z_ENABLE);
        let has_s = r::DB_STENCIL_INFO_FORMAT.get(s_info) != e::STENCIL_INVALID
            && on(r::DB_DEPTH_CONTROL_STENCIL_ENABLE);
        if on(r::DB_DEPTH_CONTROL_DEPTH_BOUNDS_ENABLE) {
            return Err(unsupported("a depth bounds test".into()));
        }
        if r::DB_Z_INFO_NUM_SAMPLES.get(info) != 0 {
            return Err(unsupported("a depth of more samples than one".into()));
        }
        let (view, view1) = (regs.get(r::DB_DEPTH_VIEW), regs.get(r::DB_DEPTH_VIEW1));
        let size = regs.get(r::DB_DEPTH_SIZE_XY);
        let last = r::DB_DEPTH_VIEW_SLICE_MAX.get(view);
        let plane = |bpe, lo: Reg, hi: u32| {
            let surface = Surface {
                tiling: Tiling::Swizzle64K2d,
                dim: Dim::D2,
                bpe,
                samples: 1,
                width: r::DB_DEPTH_SIZE_XY_X_MAX.get(size) + 1,
                height: r::DB_DEPTH_SIZE_XY_Y_MAX.get(size) + 1,
                layers: last + 1,
                levels: r::DB_Z_INFO_MAXMIP.get(info) + 1,
            };
            let va = (u64::from(regs.get(lo)) | u64::from(hi) << 32) << 8;
            let layer = r::DB_DEPTH_VIEW_SLICE_START.get(view) + layer;
            Plane::of(va, surface, r::DB_DEPTH_VIEW1_MIPID.get(view1), layer)
        };
        let z_hi = r::DB_Z_WRITE_BASE_HI_BASE_HI.get(regs.get(r::DB_Z_WRITE_BASE_HI));
        let s_hi = regs.get(r::DB_STENCIL_WRITE_BASE_HI);
        let s_hi = r::DB_STENCIL_WRITE_BASE_HI_BASE_HI.get(s_hi);
        let halves = format == e::Z_16;
        let bpe = if halves { 2 } else { 4 };
        let ops = regs.get(r::DB_STENCIL_CONTROL);
        let reference = regs.get(r::DB_STENCIL_REF);
        let read = regs.get(r::DB_STENCIL_READ_MASK);
        let write = regs.get(r::DB_STENCIL_WRITE_MASK);
        let front = Side {
            compare: r::DB_DEPTH_CONTROL_STENCILFUNC.get(control),
            fail: r::DB_STENCIL_CONTROL_STENCILFAIL.get(ops),
            depth_fail: r::DB_STENCIL_CONTROL_STENCILZFAIL.get(ops),
            pass: r::DB_STENCIL_CONTROL_STENCILZPASS.get(ops),
            reference: r::DB_STENCIL_REF_TESTVAL.get(reference),
            read: r::DB_STENCIL_READ_MASK_TESTMASK.get(read),
            write: r::DB_STENCIL_WRITE_MASK_WRITEMASK.get(write),
        };
        let back = Side {
            compare: r::DB_DEPTH_CONTROL_STENCILFUNC_BF.get(control),
            fail: r::DB_STENCIL_CONTROL_STENCILFAIL_BF.get(ops),
            depth_fail: r::DB_STENCIL_CONTROL_STENCILZFAIL_BF.get(ops),
            pass: r::DB_STENCIL_CONTROL_STENCILZPASS_BF.get(ops),
            reference: r::DB_STENCIL_REF_TESTVAL_BF.get(reference),
            read: r::DB_STENCIL_READ_MASK_TESTMASK_BF.get(read),
            write: r::DB_STENCIL_WRITE_MASK_WRITEMASK_BF.get(write),
        };
        Ok(Self {
            z: match has_z {
                true => Some(plane(bpe, r::DB_Z_WRITE_BASE, z_hi)?),
                false => None,
            },
            stencil: match has_s {
                true => Some(plane(1, r::DB_STENCIL_WRITE_BASE, s_hi)?),
                false => None,
            },
            halves,
            writes: on(r::DB_DEPTH_CONTROL_Z_WRITE_ENABLE)
                && r::DB_DEPTH_VIEW1_Z_READ_ONLY.get(view1) == 0,
            compare: r::DB_DEPTH_CONTROL_ZFUNC.get(control),
            sides: [front, back],
        })
    }

    pub(crate) fn test(
        &self,
        at: [u32; 2],
        z: f32,
        back: bool,
        mem: &mut dyn Space,
    ) -> Result<bool, SimError> {
        let side = &self.sides[usize::from(back)];
        let place = self.stencil.as_ref().and_then(|p| p.at(at));
        let mut held = [0u8; 1];
        if let Some(va) = place {
            mem.read(va, &mut held)?;
        }
        let old = u32::from(held[0]);
        let masked = |v: u32| f64::from(v & side.read);
        let s_pass = place.is_none() || compares(side.compare, masked(side.reference), masked(old));
        let mut z_pass = true;
        if let Some(va) = self.z.as_ref().and_then(|p| p.at(at)) {
            let mut b = [0u8; 4];
            let b = &mut b[..if self.halves { 2 } else { 4 }];
            mem.read(va, b)?;
            let half = (f64::from(z) * 65535.0 + 0.5) as u16;
            let (new, was) = match *b {
                [lo, hi] => (f64::from(half), f64::from(u16::from_le_bytes([lo, hi]))),
                [a, b, c, d] => (f64::from(z), f64::from(f32::from_le_bytes([a, b, c, d]))),
                _ => (0.0, 0.0),
            };
            z_pass = compares(self.compare, new, was);
            if s_pass && z_pass && self.writes {
                match self.halves {
                    true => mem.write(va, &half.to_le_bytes())?,
                    false => mem.write(va, &z.to_le_bytes())?,
                }
            }
        }
        if let Some(va) = place {
            let op = match (s_pass, z_pass) {
                (false, _) => side.fail,
                (_, false) => side.depth_fail,
                _ => side.pass,
            };
            mem.write(va, &[side.changed(op, old) as u8])?;
        }
        Ok(s_pass && z_pass)
    }
}
