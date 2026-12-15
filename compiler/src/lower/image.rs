use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, Ptr, need_op, need_result, need_ty};
use crate::gfx12::isa_defs as d;
use crate::ir::{BinOp, BlockId, BufAtomic, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvInst;
use crate::spirv_defs as spv;

/// The image instructions' number for a cube.
pub(super) const CUBE: u8 = 3;

/// What follows an image instruction's operand mask, by the bit that
/// names each.
#[derive(Default)]
struct Operands {
    mask: u32,
    bias: Option<u32>,
    lod: Option<u32>,
    offset: Option<u32>,
    sample: Option<u32>,
}

/// The operand bits that say how a texel is reached by other invocations
/// and carry no id.
const VISIBILITY: u32 = spv::IMAGE_OPERANDS_MAKETEXELAVAILABLE
    | spv::IMAGE_OPERANDS_MAKETEXELVISIBLE
    | spv::IMAGE_OPERANDS_NONPRIVATETEXEL;
/// Bits that carry no id and say nothing the lowering acts on: a texel's
/// sign is its type's, and no access is cached.
const IDLE: u32 = spv::IMAGE_OPERANDS_SIGNEXTEND
    | spv::IMAGE_OPERANDS_ZEROEXTEND
    | spv::IMAGE_OPERANDS_NONTEMPORAL;
const OFFSET: u32 = spv::IMAGE_OPERANDS_CONSTOFFSET | spv::IMAGE_OPERANDS_OFFSET;

#[derive(Debug, Clone)]
pub(super) struct Texel {
    rsrc: Val,
    dim: u8,
    coords: Vec<Val>,
}

impl Texel {
    pub(super) fn atomic(self, op: BufAtomic, data: Val) -> Op {
        Op::ImageAtomic {
            op,
            rsrc: self.rsrc,
            coords: self.coords,
            data,
            dim: self.dim,
        }
    }
}

struct Image {
    rsrc: Val,
    sampler: Option<Val>,
    dim: u8,
    arrayed: bool,
    coherent: bool,
}

impl LowerCtx<'_> {
    pub(super) fn lower_image(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let target = self.get_val(blk, need_op(&inst.operands, 0, "an image instruction")?)?;
        if let LoweredVal::Ptr(Ptr::TexelBuffer { rsrc, coherent }) = target {
            return self.texel_buffer(blk, inst, rsrc, coherent);
        }
        match inst.opcode {
            spv::OPIMAGEREAD => self.image_read(blk, inst),
            spv::OPIMAGEWRITE => self.image_write(blk, inst),
            spv::OPSAMPLEDIMAGE => {
                let res = need_result(inst, "OpSampledImage")?;
                let img = self.image(blk, need_op(&inst.operands, 0, "OpSampledImage")?)?;
                let samp = match self.get_val(blk, need_op(&inst.operands, 1, "OpSampledImage")?)? {
                    LoweredVal::Ptr(Ptr::Sampler(s)) => s,
                    _ => {
                        return Err(CompileError::new(
                            "OpSampledImage operand 1 is not a sampler",
                        ));
                    }
                };
                let ptr = Ptr::Image {
                    rsrc: img.rsrc,
                    sampler: Some(samp),
                    dim: img.dim,
                    arrayed: img.arrayed,
                    coherent: img.coherent,
                };
                self.set_val(res, LoweredVal::Ptr(ptr));
                Ok(())
            }
            spv::OPIMAGE => {
                let res = need_result(inst, "OpImage")?;
                let img = self.image(blk, need_op(&inst.operands, 0, "OpImage")?)?;
                let ptr = Ptr::Image {
                    rsrc: img.rsrc,
                    sampler: None,
                    dim: img.dim,
                    arrayed: img.arrayed,
                    coherent: img.coherent,
                };
                self.set_val(res, LoweredVal::Ptr(ptr));
                Ok(())
            }
            spv::OPIMAGEFETCH => self.image_fetch(blk, inst),
            spv::OPIMAGEGATHER => self.image_gather(blk, inst),
            spv::OPIMAGEQUERYLOD => self.image_query_lod(blk, inst),
            spv::OPIMAGEQUERYSIZELOD | spv::OPIMAGEQUERYSIZE | spv::OPIMAGEQUERYLEVELS => {
                self.image_query(blk, inst)
            }
            _ => self.image_sample(blk, inst),
        }
    }

    fn image(&mut self, blk: BlockId, id: u32) -> Result<Image, CompileError> {
        match self.get_val(blk, id)? {
            LoweredVal::Ptr(Ptr::Image {
                rsrc,
                sampler,
                dim,
                arrayed,
                coherent,
            }) => Ok(Image {
                rsrc,
                sampler,
                dim,
                arrayed,
                coherent,
            }),
            _ => Err(CompileError::new(format!(
                "spir-v id %{id} is not an image"
            ))),
        }
    }

    fn coords(&mut self, blk: BlockId, id: u32, n: usize) -> Result<Vec<Val>, CompileError> {
        let all = self.get_val(blk, id)?.as_components()?;
        if all.len() < n {
            return Err(CompileError::new(format!(
                "an image address of {} components where {n} are needed",
                all.len()
            )));
        }
        Ok(all[..n].iter().map(|&c| self.ensure_vgpr(blk, c)).collect())
    }

    fn texel(&mut self, blk: BlockId, res: u32, v: Val) {
        let vs = (0..4)
            .map(|c| self.func.emit(blk, ValInfo::V1, Op::Extract(v, c)))
            .collect();
        self.set_val(res, LoweredVal::Vec(vs));
    }

    /// The operands after the mask at `at`. An instruction says which it
    /// `takes`, and one it does not is refused here, so none is dropped.
    fn image_operands(
        inst: &SpvInst,
        at: usize,
        takes: u32,
        what: &str,
    ) -> Result<Operands, CompileError> {
        let Some(&mask) = inst.operands.get(at) else {
            return Ok(Operands::default());
        };
        let refused = mask & !(takes | IDLE);
        if refused != 0 {
            return Err(CompileError::new(format!(
                "image operands {refused:#x} on {what} are not supported"
            )));
        }
        let mut rest = inst.operands[at + 1..].iter().copied();
        let mut take = |bits: u32| match mask & bits {
            0 => Ok(None),
            _ => (rest.next().map(Some))
                .ok_or_else(|| CompileError::new("an image operand named and not given")),
        };
        // In the order of their bits, which is the order they are given in.
        Ok(Operands {
            mask,
            bias: take(spv::IMAGE_OPERANDS_BIAS)?,
            lod: take(spv::IMAGE_OPERANDS_LOD)?,
            offset: take(OFFSET)?,
            sample: take(spv::IMAGE_OPERANDS_SAMPLE)?,
        })
    }

    /// Where a direction lands on a cube, as the card takes it: across and
    /// down the face it meets, each from 0 to 1, then the face's number.
    /// The face is z's if no axis is longer, else y's if x is not longer;
    /// the across and down axes of each are OpenGL's table of cube faces.
    fn cube_coords(&mut self, blk: BlockId, [x, y, z]: [Val; 3]) -> Vec<Val> {
        const V: ValInfo = ValInfo::V1;
        let k = |this: &mut Self, k: f32| this.emit_const_s(blk, k.to_bits());
        let un = |this: &mut Self, op, a| this.func.emit(blk, V, Op::Un(op, a));
        let pick = |this: &mut Self, cmp, a, b, yes, no| {
            let when = this.func.emit(blk, this.func.vcc(), Op::Cmp(cmp, a, b));
            this.select(blk, V, when, yes, no)
        };
        let [ax, ay, az] = [x, y, z].map(|c| un(self, UnOp::AbsF, c));
        let zero = k(self, 0.0);
        let one = k(self, 1.0);
        let two = k(self, 2.0);
        let longer_xy = pick(self, CmpOp::GeF, ay, ax, ay, ax);
        let of_xy = |this: &mut Self, y, x| pick(this, CmpOp::GeF, ay, ax, y, x);
        let of = |this: &mut Self, z, y, x| {
            let xy = of_xy(this, y, x);
            pick(this, CmpOp::GeF, az, longer_xy, z, xy)
        };
        let major = of(self, z, y, x);
        let minus_one = k(self, -1.0);
        let sign = pick(self, CmpOp::LtF, major, zero, minus_one, one);
        let signed_x = self.bin(blk, V, BinOp::MulF, sign, x);
        let signed_z = self.bin(blk, V, BinOp::MulF, sign, z);
        let (minus_y, minus_signed_z) = (un(self, UnOp::NegF, y), un(self, UnOp::NegF, signed_z));
        let across = of(self, signed_x, x, minus_signed_z);
        let down = of(self, minus_y, signed_z, minus_y);
        let four = k(self, 4.0);
        let pair = of(self, four, two, zero);
        let odd = pick(self, CmpOp::LtF, major, zero, one, zero);
        let face = self.bin(blk, V, BinOp::AddF, pair, odd);
        let length = un(self, UnOp::AbsF, major);
        let twice = self.bin(blk, V, BinOp::MulF, length, two);
        let scale = un(self, UnOp::Rcp, twice);
        // Hardware cube sampling expects face coordinates in [1, 2], subtracting
        // 1 internally so the exponent stays uniform across the face (`ac_nir_lower_tex_coords.c`).
        let middle = k(self, 1.5);
        let [across, down] = [across, down].map(|c| {
            let c = self.bin(blk, V, BinOp::MulF, c, scale);
            self.bin(blk, V, BinOp::AddF, c, middle)
        });
        Vec::from([across, down, face])
    }

    /// Fold a cube direction (and optional cube-array layer) into the card's
    /// cube coordinates `(s, t, face_or_layer)`. Hardware `SQ_RSRC_IMG_CUBE`
    /// keeps the face in the low 3 bits and the cube slice above them
    /// (`roundEven(layer) * 8 + face`).
    fn cube_address(&mut self, blk: BlockId, coords: &[Val], arrayed: bool) -> Vec<Val> {
        let mut out = self.cube_coords(blk, [coords[0], coords[1], coords[2]]);
        if arrayed {
            let zero = self.emit_const_s(blk, 0.0f32.to_bits());
            let layer = self
                .func
                .emit(blk, ValInfo::V1, Op::Un(UnOp::Rndne, coords[3]));
            let layer = self.bin(blk, ValInfo::V1, BinOp::MaxF, layer, zero);
            let eight = self.emit_const_s(blk, 8.0f32.to_bits());
            let scaled = self.bin(blk, ValInfo::V1, BinOp::MulF, layer, eight);
            out[2] = self.bin(blk, ValInfo::V1, BinOp::AddF, scaled, out[2]);
        }
        out
    }

    fn image_sample(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "an image sample";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let samp = img
            .sampler
            .ok_or_else(|| CompileError::new("a sample of an image with no sampler"))?;
        let coord_id = need_op(&inst.operands, 1, what)?;
        let n = address_count(img.dim, img.arrayed);
        let takes = spv::IMAGE_OPERANDS_BIAS | spv::IMAGE_OPERANDS_LOD;
        let ops = Self::image_operands(inst, 2, takes, "a sample")?;
        let (implicit, projected) = match inst.opcode {
            spv::OPIMAGESAMPLEIMPLICITLOD => (true, false),
            spv::OPIMAGESAMPLEPROJIMPLICITLOD => (true, true),
            spv::OPIMAGESAMPLEPROJEXPLICITLOD => (false, true),
            _ => (false, false),
        };
        let mut coords = if projected {
            let all = self.coords(blk, coord_id, n + 1)?;
            let rcp = self.func.emit(blk, ValInfo::V1, Op::Un(UnOp::Rcp, all[n]));
            all[..n]
                .iter()
                .map(|&c| {
                    self.func
                        .emit(blk, ValInfo::V1, Op::Bin(BinOp::MulF, c, rcp))
                })
                .collect()
        } else {
            self.coords(blk, coord_id, n)?
        };
        if img.dim == CUBE {
            coords = self.cube_address(blk, &coords, img.arrayed);
        }
        let op = match (implicit, ops.bias, ops.lod) {
            (true, _, None) if !self.whole_quads => {
                return Err(CompileError::new(
                    "implicit-lod sampling outside a pixel shader running in whole quads",
                ));
            }
            // Implicit derivatives read the quad's other lanes.
            (true, None, None) => d::OP_IMAGE_SAMPLE,
            (true, Some(bias), None) => {
                let b = self.get_val(blk, bias)?.first()?;
                coords.insert(0, self.ensure_vgpr(blk, b));
                d::OP_IMAGE_SAMPLE_B
            }
            (false, None, Some(lod)) => {
                match self.known(lod) {
                    // A level of 0.0 is the sample with no lod.
                    Some(0) => d::OP_IMAGE_SAMPLE_LZ,
                    _ => {
                        let l = self.get_val(blk, lod)?.first()?;
                        coords.push(self.ensure_vgpr(blk, l));
                        d::OP_IMAGE_SAMPLE_L
                    }
                }
            }
            _ => {
                return Err(CompileError::new(format!(
                    "image operands {:#x} on a sample are not supported",
                    ops.mask
                )));
            }
        };
        let texel = self.func.emit(
            blk,
            ValInfo::vgpr(4),
            Op::ImageSample {
                op,
                rsrc: img.rsrc,
                samp,
                coords,
                dim: img.dim,
                dmask: 0xf,
            },
        );
        self.texel(blk, res, texel);
        Ok(())
    }

    fn image_gather(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "OpImageGather";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let samp = img
            .sampler
            .ok_or_else(|| CompileError::new("a gather of an image with no sampler"))?;
        if !matches!(img.dim, 1 | CUBE | 5) {
            return Err(CompileError::new(format!(
                "a gather of an image of dimension {}",
                img.dim
            )));
        }
        let coord_id = need_op(&inst.operands, 1, what)?;
        let comp_id = need_op(&inst.operands, 2, what)?;
        let comp = self
            .known(comp_id)
            .filter(|&c| c < 4)
            .ok_or_else(|| CompileError::new("a gather's component is not a constant 0..3"))?;
        Self::image_operands(inst, 3, 0, "a gather")?;
        let mut coords = self.coords(blk, coord_id, address_count(img.dim, img.arrayed))?;
        if img.dim == CUBE {
            coords = self.cube_address(blk, &coords, img.arrayed);
        }
        let texel = self.func.emit(
            blk,
            ValInfo::vgpr(4),
            Op::ImageSample {
                op: d::OP_IMAGE_GATHER4_LZ,
                rsrc: img.rsrc,
                samp,
                coords,
                dim: img.dim,
                dmask: 1u8 << comp,
            },
        );
        self.texel(blk, res, texel);
        Ok(())
    }

    /// An image instruction on a texel buffer, whose one address is the
    /// element's index.
    fn texel_buffer(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
        rsrc: Val,
        coherent: bool,
    ) -> Result<(), CompileError> {
        let what = "an instruction on a texel buffer";
        match inst.opcode {
            spv::OPIMAGE => {
                let ptr = Ptr::TexelBuffer { rsrc, coherent };
                self.set_val(need_result(inst, what)?, LoweredVal::Ptr(ptr));
            }
            spv::OPIMAGEQUERYSIZE => {
                // A buffer descriptor's third dword is the elements it binds.
                let n = self.func.emit(blk, ValInfo::S1, Op::Extract(rsrc, 2));
                self.set_val(need_result(inst, what)?, LoweredVal::Scalar(n));
            }
            spv::OPIMAGEFETCH | spv::OPIMAGEREAD => {
                let res = need_result(inst, what)?;
                let width = self.spv.components(need_ty(inst, what)?)? as u8;
                let vindex = self.coords(blk, need_op(&inst.operands, 1, what)?, 1)?[0];
                Self::image_operands(inst, 2, 0, "a texel buffer")?;
                let op = Op::BufferLoadFormat {
                    rsrc,
                    vindex,
                    offset: 0,
                    width,
                };
                let loaded = self.func.emit(blk, ValInfo::vgpr(width), op);
                let each = (0..width).map(|c| match width {
                    1 => loaded,
                    _ => self.func.emit(blk, ValInfo::V1, Op::Extract(loaded, c)),
                });
                let each: Vec<Val> = each.collect();
                self.set_val(res, LoweredVal::from_components(each));
            }
            spv::OPIMAGEWRITE => {
                let vindex = self.coords(blk, need_op(&inst.operands, 1, what)?, 1)?[0];
                let texel = self.get_val(blk, need_op(&inst.operands, 2, what)?)?;
                let zero = self.emit_const_s(blk, 0);
                let mut data: Vec<Val> = texel.as_components()?;
                data.resize(4, zero);
                let data = data.into_iter().map(|c| self.ensure_vgpr(blk, c)).collect();
                let data = self.func.emit(blk, ValInfo::V4, Op::Combine(data));
                let op = Op::BufferStoreFormat {
                    rsrc,
                    vindex,
                    soffset: zero,
                    data,
                    offset: 0,
                    coherent,
                };
                self.without_helpers(blk, |this| this.func.emit_void(blk, op));
            }
            op => {
                return Err(CompileError::new(format!(
                    "spir-v opcode {op} on a texel buffer"
                )));
            }
        }
        Ok(())
    }

    /// The level a sample here would take, clamped and then as computed,
    /// which is the order of the card's two results. A layer has no part
    /// in it, so the card is told of the image without its layers.
    fn image_query_lod(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "OpImageQueryLod";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let samp = img
            .sampler
            .ok_or_else(|| CompileError::new("a level query of an image with no sampler"))?;
        if !self.whole_quads {
            return Err(CompileError::new(
                "a level query outside a pixel shader running in whole quads",
            ));
        }
        let coord_id = need_op(&inst.operands, 1, what)?;
        let (dim, coords) = match img.dim {
            CUBE => {
                let all = self.coords(blk, coord_id, 3)?;
                let mut on_face = self.cube_coords(blk, [all[0], all[1], all[2]]);
                on_face.truncate(2);
                (1, on_face)
            }
            4 | 5 => (
                img.dim - 4,
                self.coords(blk, coord_id, usize::from(img.dim - 3))?,
            ),
            dim => (dim, self.coords(blk, coord_id, address_count(dim, false))?),
        };
        let op = Op::ImageSample {
            op: d::OP_IMAGE_GET_LOD,
            rsrc: img.rsrc,
            samp,
            coords,
            dim,
            dmask: 0b11,
        };
        let got = self.func.emit(blk, ValInfo::vgpr(2), op);
        let each = (0..2).map(|c| self.func.emit(blk, ValInfo::V1, Op::Extract(got, c)));
        let each: Vec<Val> = each.collect();
        self.set_val(res, LoweredVal::Vec(each));
        Ok(())
    }

    fn image_fetch(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageFetch")?;
        let img = self.image(blk, need_op(&inst.operands, 0, "OpImageFetch")?)?;
        let mut coords = self.coords(
            blk,
            need_op(&inst.operands, 1, "OpImageFetch")?,
            address_count(img.dim, img.arrayed),
        )?;
        let takes = OFFSET | spv::IMAGE_OPERANDS_LOD | spv::IMAGE_OPERANDS_SAMPLE;
        let ops = Self::image_operands(inst, 2, takes, "a fetch")?;
        if let Some(offset) = ops.offset {
            // A fetch names whole texels, so its offset is a sum.
            let by = self.get_val(blk, offset)?.as_components()?;
            for (c, o) in coords.iter_mut().zip(by) {
                let o = self.ensure_vgpr(blk, o);
                *c = self.func.emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, *c, o));
            }
        }
        let op = match (ops.lod, ops.sample) {
            (None, None) => d::OP_IMAGE_LOAD,
            (Some(lod), None) if self.known(lod) == Some(0) => d::OP_IMAGE_LOAD,
            (Some(lod), None) => {
                let l = self.get_val(blk, lod)?.first()?;
                coords.push(self.ensure_vgpr(blk, l));
                d::OP_IMAGE_LOAD_MIP
            }
            (None, Some(sample)) => {
                let s = self.get_val(blk, sample)?.first()?;
                coords.push(self.ensure_vgpr(blk, s));
                d::OP_IMAGE_LOAD
            }
            (Some(_), Some(_)) => {
                return Err(CompileError::new(format!(
                    "image operands {:#x} on a fetch are not supported",
                    ops.mask
                )));
            }
        };
        let texel = self.func.emit(
            blk,
            ValInfo::vgpr(4),
            Op::ImageLoad {
                op,
                rsrc: img.rsrc,
                coords,
                dim: img.dim,
                dmask: 0xf,
                coherent: img.coherent,
            },
        );
        self.texel(blk, res, texel);
        Ok(())
    }

    fn image_query(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "an image query";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let level = match inst.opcode {
            spv::OPIMAGEQUERYSIZELOD => self
                .get_val(blk, need_op(&inst.operands, 1, what)?)?
                .as_scalar()?,
            _ => self.emit_const_s(blk, 0),
        };
        let dmask: u8 = match (inst.opcode, img.dim, img.arrayed) {
            (spv::OPIMAGEQUERYLEVELS, _, _) => 0b1000,
            (_, 0, _) => 0b0001,
            (_, 1, _) | (_, CUBE, false) => 0b0011,
            (_, 2 | 5, _) | (_, CUBE, true) => 0b0111,
            (_, dim, _) => {
                return Err(CompileError::new(format!(
                    "the size of an image of dimension {dim}, which no card has been asked"
                )));
            }
        };
        let width = dmask.count_ones() as u8;
        if self.spv.components(need_ty(inst, what)?)? != usize::from(width) {
            return Err(CompileError::new(format!(
                "an image query of dimension {} that does not give {width} components",
                img.dim
            )));
        }
        let level = self.ensure_vgpr(blk, level);
        let hw_dim = if img.dim == CUBE && img.arrayed {
            5
        } else {
            img.dim
        };
        let op = Op::ImageLoad {
            op: d::OP_IMAGE_GET_RESINFO,
            rsrc: img.rsrc,
            coords: Vec::from([level]),
            dim: hw_dim,
            dmask,
            coherent: false,
        };
        let got = self.func.emit(blk, ValInfo::vgpr(width), op);
        let mut each: Vec<Val> = (0..width)
            .map(|c| self.func.emit(blk, ValInfo::V1, Op::Extract(got, c)))
            .collect();
        if inst.opcode != spv::OPIMAGEQUERYLEVELS && img.dim == CUBE && img.arrayed {
            // The descriptor counts faces (`6 * cubes`); divide by 6 exactly for all u32.
            let magic = self.emit_const_s(blk, 0xaaaa_aaab);
            let two = self.emit_const_s(blk, 2);
            let hi = self.bin(blk, ValInfo::V1, BinOp::MulHiU, each[2], magic);
            each[2] = self.bin(blk, ValInfo::V1, BinOp::Lshr, hi, two);
        }
        self.set_val(res, LoweredVal::from_components(each));
        Ok(())
    }

    pub(super) fn texel_pointer(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageTexelPointer")?;
        let img_id = need_op(&inst.operands, 0, "OpImageTexelPointer")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageTexelPointer")?;
        let sample_id = need_op(&inst.operands, 2, "OpImageTexelPointer")?;
        let Ptr::Image { rsrc, dim, .. } = self.resolve_ptr(blk, img_id)? else {
            return Err(CompileError::new(
                "OpImageTexelPointer into what is no image with texels of its own",
            ));
        };
        let mut coords: Vec<Val> = self
            .get_val(blk, coord_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        if matches!(dim, 6 | 7) {
            let s = self.get_val(blk, sample_id)?.as_scalar()?;
            coords.push(self.ensure_vgpr(blk, s));
        }
        let dim = if dim == CUBE { 5 } else { dim };
        let texel = Ptr::Texel(Texel { rsrc, dim, coords });
        self.set_val(res, LoweredVal::Ptr(texel));
        Ok(())
    }

    pub(super) fn texel_load(&mut self, blk: BlockId, texel: Texel) -> Val {
        let Texel { rsrc, dim, coords } = texel;
        let load = Op::ImageLoad {
            op: d::OP_IMAGE_LOAD,
            rsrc,
            coords,
            dim,
            dmask: 1,
            coherent: true,
        };
        self.func.emit(blk, ValInfo::V1, load)
    }

    pub(super) fn texel_store(&mut self, blk: BlockId, texel: Texel, data: Val) {
        let Texel { rsrc, dim, coords } = texel;
        let store = Op::ImageStore {
            rsrc,
            coords,
            data: self.ensure_vgpr(blk, data),
            dim,
            dmask: 1,
            coherent: true,
        };
        self.without_helpers(blk, |this| this.func.emit_void(blk, store));
    }

    fn image_read(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageRead")?;
        let res_ty = need_ty(inst, "OpImageRead")?;
        let img_id = need_op(&inst.operands, 0, "OpImageRead")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageRead")?;
        if let LoweredVal::Ptr(Ptr::Subpass { rsrc, ms }) = self.get_val(blk, img_id)? {
            return self.subpass_read(blk, inst, rsrc, ms);
        }
        let LoweredVal::Ptr(Ptr::Image {
            rsrc,
            dim,
            coherent,
            ..
        }) = self.get_val(blk, img_id)?
        else {
            return Err(CompileError::new("OpImageRead operand 0 is not an image"));
        };
        let raw_coords = self.get_val(blk, coord_id)?.as_components()?;
        let mut coords: Vec<Val> = raw_coords
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let takes = spv::IMAGE_OPERANDS_SAMPLE | VISIBILITY;
        let ops = Self::image_operands(inst, 2, takes, "an image read")?;
        let coherent = coherent || ops.mask & VISIBILITY != 0;
        if let Some(sample) = ops.sample {
            let s = self.get_val(blk, sample)?.first()?;
            coords.push(self.ensure_vgpr(blk, s));
        }
        let width = self.spv.components(res_ty)?;
        let dmask = ((1u8 << width.min(4)) - 1).max(1);
        let hw_dim = if dim == CUBE { 5 } else { dim };
        let loaded = self.func.emit(
            blk,
            ValInfo::vgpr(width as u8),
            Op::ImageLoad {
                op: d::OP_IMAGE_LOAD,
                rsrc,
                coords,
                dim: hw_dim,
                dmask,
                coherent,
            },
        );
        let out = if width == 1 {
            LoweredVal::Scalar(loaded)
        } else {
            let vs = (0..width)
                .map(|c| {
                    self.func
                        .emit(blk, ValInfo::V1, Op::Extract(loaded, c as u8))
                })
                .collect();
            LoweredVal::Vec(vs)
        };
        self.set_val(res, out);
        Ok(())
    }

    /// An input attachment's texel at the fragment's pixel, moved by the
    /// read's coordinate, in the layer of its view. The instruction takes the
    /// layer even when the view has one (`ac_get_sampler_dim`).
    fn subpass_read(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
        rsrc: Val,
        ms: bool,
    ) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageRead")?;
        let res_ty = need_ty(inst, "OpImageRead")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageRead")?;
        let fc = self
            .ps_frag_coord
            .ok_or_else(|| CompileError::new("an input attachment read outside a fragment"))?;
        let moved = self.get_val(blk, coord_id)?.as_components()?;
        let mut coords = Vec::with_capacity(4);
        for (axis, &by) in moved.iter().take(2).enumerate() {
            let pixel = self.un(blk, ValInfo::V1, UnOp::CvtU32F32, fc[axis]);
            coords.push(self.bin(blk, ValInfo::V1, BinOp::Add, pixel, by));
        }
        let layer = match self.view_index {
            Some(v) => v,
            None => self.emit_const_s(blk, 0),
        };
        coords.push(self.ensure_vgpr(blk, layer));
        let takes = spv::IMAGE_OPERANDS_SAMPLE | VISIBILITY;
        let ops = Self::image_operands(inst, 2, takes, "an input attachment read")?;
        if ms {
            let sample = ops.sample.ok_or_else(|| {
                CompileError::new("a multisampled input attachment read with no sample")
            })?;
            let s = self.get_val(blk, sample)?.first()?;
            coords.push(self.ensure_vgpr(blk, s));
        }
        let width = self.spv.components(res_ty)?;
        let loaded = self.func.emit(
            blk,
            ValInfo::vgpr(width as u8),
            Op::ImageLoad {
                op: d::OP_IMAGE_LOAD,
                rsrc,
                coords,
                dim: if ms { 7 } else { 5 },
                dmask: ((1u8 << width.min(4)) - 1).max(1),
                coherent: false,
            },
        );
        let out = if width == 1 {
            LoweredVal::Scalar(loaded)
        } else {
            LoweredVal::Vec(
                (0..width)
                    .map(|c| {
                        self.func
                            .emit(blk, ValInfo::V1, Op::Extract(loaded, c as u8))
                    })
                    .collect(),
            )
        };
        self.set_val(res, out);
        Ok(())
    }

    fn image_write(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let img_id = need_op(&inst.operands, 0, "OpImageWrite")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageWrite")?;
        let texel_id = need_op(&inst.operands, 2, "OpImageWrite")?;
        let LoweredVal::Ptr(Ptr::Image {
            rsrc,
            dim,
            coherent,
            ..
        }) = self.get_val(blk, img_id)?
        else {
            return Err(CompileError::new("OpImageWrite operand 0 is not an image"));
        };
        let mut coords: Vec<Val> = self
            .get_val(blk, coord_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let takes = spv::IMAGE_OPERANDS_SAMPLE | VISIBILITY;
        let ops = Self::image_operands(inst, 3, takes, "an image write")?;
        let coherent = coherent || ops.mask & VISIBILITY != 0;
        if let Some(sample) = ops.sample {
            let s = self.get_val(blk, sample)?.first()?;
            coords.push(self.ensure_vgpr(blk, s));
        }
        let comps: Vec<Val> = self
            .get_val(blk, texel_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let Some(&first) = comps.first() else {
            return Err(CompileError::new("a texel of no dwords"));
        };
        let width = comps.len().min(4);
        let dmask = (1u8 << width) - 1;
        let data = if width == 1 {
            first
        } else {
            self.func.emit(
                blk,
                ValInfo::vgpr(width as u8),
                Op::Combine(comps[..width].to_vec()),
            )
        };
        let hw_dim = if dim == CUBE { 5 } else { dim };
        let op = Op::ImageStore {
            rsrc,
            coords,
            data,
            dim: hw_dim,
            dmask,
            coherent,
        };
        self.without_helpers(blk, |this| this.func.emit_void(blk, op));
        Ok(())
    }
}

fn address_count(dim: u8, arrayed: bool) -> usize {
    match (dim, arrayed) {
        (0, _) => 1,
        (1 | 4 | 6, _) => 2,
        (CUBE, true) => 4,
        _ => 3,
    }
}
