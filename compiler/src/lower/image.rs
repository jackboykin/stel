use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, Ptr, need_op, need_result, need_ty};
use crate::gfx12::isa_defs as d;
use crate::ir::{BinOp, BlockId, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvInst;
use crate::spirv_defs as spv;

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

struct Image {
    rsrc: Val,
    sampler: Option<Val>,
    dim: u8,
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
                    coherent: img.coherent,
                };
                self.set_val(res, LoweredVal::Ptr(ptr));
                Ok(())
            }
            spv::OPIMAGEFETCH => self.image_fetch(blk, inst),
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
                coherent,
            }) => Ok(Image {
                rsrc,
                sampler,
                dim,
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

    fn image_operands(inst: &SpvInst, at: usize) -> Result<Operands, CompileError> {
        let Some(&mask) = inst.operands.get(at) else {
            return Ok(Operands::default());
        };
        let refused = spv::IMAGE_OPERANDS_GRAD
            | spv::IMAGE_OPERANDS_CONSTOFFSETS
            | spv::IMAGE_OPERANDS_MINLOD;
        if mask & refused != 0 {
            return Err(CompileError::new(format!(
                "image operands {mask:#x} are not supported"
            )));
        }
        let mut rest = inst.operands[at + 1..].iter().copied();
        let mut take = |bits: u32| match mask & bits {
            0 => Ok(None),
            _ => (rest.next().map(Some))
                .ok_or_else(|| CompileError::new("an image operand named and not given")),
        };
        Ok(Operands {
            mask,
            bias: take(spv::IMAGE_OPERANDS_BIAS)?,
            lod: take(spv::IMAGE_OPERANDS_LOD)?,
            offset: take(spv::IMAGE_OPERANDS_CONSTOFFSET | spv::IMAGE_OPERANDS_OFFSET)?,
            sample: take(spv::IMAGE_OPERANDS_SAMPLE)?,
        })
    }

    fn image_sample(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "an image sample";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let samp = img
            .sampler
            .ok_or_else(|| CompileError::new("a sample of an image with no sampler"))?;
        let coord_id = need_op(&inst.operands, 1, what)?;
        let n = address_count(img.dim);
        let ops = Self::image_operands(inst, 2)?;
        let mut coords = if inst.opcode == spv::OPIMAGESAMPLEPROJIMPLICITLOD {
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
        let implicit = inst.opcode != spv::OPIMAGESAMPLEEXPLICITLOD;
        let op = match (implicit, ops.bias, ops.lod) {
            _ if ops.offset.is_some() || ops.sample.is_some() => {
                return Err(CompileError::new(format!(
                    "image operands {:#x} on a sample are not supported",
                    ops.mask
                )));
            }
            (true, _, None) if !self.whole_quads => {
                return Err(CompileError::new(
                    "implicit-lod sampling outside a pixel shader running in whole quads",
                ));
            }
            // Implicit derivatives read the quad's other lanes.
            (true, None, None) => d::OP_IMAGE_SAMPLE,
            (true, Some(bias), None) => {
                let b = self.get_val(blk, bias)?.as_components()?[0];
                coords.insert(0, self.ensure_vgpr(blk, b));
                d::OP_IMAGE_SAMPLE_B
            }
            (false, None, Some(lod)) => {
                match self.known(lod) {
                    // A level of 0.0 is the sample with no lod.
                    Some(0) => d::OP_IMAGE_SAMPLE_LZ,
                    _ => {
                        let l = self.get_val(blk, lod)?.as_components()?[0];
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
                let ops = Self::image_operands(inst, 2)?;
                if ops.bias.or(ops.lod).or(ops.offset).or(ops.sample).is_some() {
                    return Err(CompileError::new(format!(
                        "image operands {:#x} on a texel buffer",
                        ops.mask
                    )));
                }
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
                self.func.emit_void(blk, op);
            }
            op => {
                return Err(CompileError::new(format!(
                    "spir-v opcode {op} on a texel buffer"
                )));
            }
        }
        Ok(())
    }

    fn image_fetch(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageFetch")?;
        let img = self.image(blk, need_op(&inst.operands, 0, "OpImageFetch")?)?;
        let mut coords = self.coords(
            blk,
            need_op(&inst.operands, 1, "OpImageFetch")?,
            address_count(img.dim),
        )?;
        let ops = Self::image_operands(inst, 2)?;
        if let Some(offset) = ops.offset {
            // A fetch names whole texels, so its offset is a sum.
            let by = self.get_val(blk, offset)?.as_components()?;
            for (c, o) in coords.iter_mut().zip(by) {
                let o = self.ensure_vgpr(blk, o);
                *c = self.func.emit(blk, ValInfo::V1, Op::Bin(BinOp::Add, *c, o));
            }
        }
        let op = match (ops.bias, ops.lod, ops.sample) {
            (None, None, None) => d::OP_IMAGE_LOAD,
            (None, Some(lod), None) if self.known(lod) == Some(0) => d::OP_IMAGE_LOAD,
            (None, Some(lod), None) => {
                let l = self.get_val(blk, lod)?.as_components()?[0];
                coords.push(self.ensure_vgpr(blk, l));
                d::OP_IMAGE_LOAD_MIP
            }
            (None, None, Some(sample)) => {
                let s = self.get_val(blk, sample)?.as_components()?[0];
                coords.push(self.ensure_vgpr(blk, s));
                d::OP_IMAGE_LOAD
            }
            _ => {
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
        let dmask: u8 = match (inst.opcode, img.dim) {
            (spv::OPIMAGEQUERYLEVELS, _) => 0b1000,
            (_, 0) => 0b0001,
            (_, 1) => 0b0011,
            (_, 2 | 5) => 0b0111,
            (_, dim) => {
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
        let op = Op::ImageLoad {
            op: d::OP_IMAGE_GET_RESINFO,
            rsrc: img.rsrc,
            coords: Vec::from([level]),
            dim: img.dim,
            dmask,
            coherent: false,
        };
        let got = self.func.emit(blk, ValInfo::vgpr(width), op);
        let each = (0..width).map(|c| self.func.emit(blk, ValInfo::V1, Op::Extract(got, c)));
        let each: Vec<Val> = each.collect();
        self.set_val(res, LoweredVal::from_components(each));
        Ok(())
    }

    fn image_read(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageRead")?;
        let res_ty = need_ty(inst, "OpImageRead")?;
        let img_id = need_op(&inst.operands, 0, "OpImageRead")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageRead")?;
        let (rsrc, dim, coherent) = match self.get_val(blk, img_id)? {
            LoweredVal::Ptr(Ptr::Image {
                rsrc,
                dim,
                coherent,
                ..
            }) => (rsrc, dim, coherent),
            _ => return Err(CompileError::new("OpImageRead operand 0 is not an image")),
        };
        let raw_coords = self.get_val(blk, coord_id)?.as_components()?;
        let mut coords: Vec<Val> = raw_coords
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let ops = Self::image_operands(inst, 2)?;
        let coherent = coherent
            || (ops.mask
                & (spv::IMAGE_OPERANDS_MAKETEXELVISIBLE | spv::IMAGE_OPERANDS_NONPRIVATETEXEL)
                != 0);
        if let Some(sample) = ops.sample {
            let s = self.get_val(blk, sample)?.as_components()?[0];
            coords.push(self.ensure_vgpr(blk, s));
        }
        let width = self.spv.components(res_ty)?;
        let dmask = ((1u8 << width.min(4)) - 1).max(1);
        let loaded = self.func.emit(
            blk,
            ValInfo::vgpr(width as u8),
            Op::ImageLoad {
                op: d::OP_IMAGE_LOAD,
                rsrc,
                coords,
                dim,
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

    fn image_write(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let img_id = need_op(&inst.operands, 0, "OpImageWrite")?;
        let coord_id = need_op(&inst.operands, 1, "OpImageWrite")?;
        let texel_id = need_op(&inst.operands, 2, "OpImageWrite")?;
        let (rsrc, dim, coherent) = match self.get_val(blk, img_id)? {
            LoweredVal::Ptr(Ptr::Image {
                rsrc,
                dim,
                coherent,
                ..
            }) => (rsrc, dim, coherent),
            _ => return Err(CompileError::new("OpImageWrite operand 0 is not an image")),
        };
        let mut coords: Vec<Val> = self
            .get_val(blk, coord_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let ops = Self::image_operands(inst, 3)?;
        let coherent = coherent
            || (ops.mask
                & (spv::IMAGE_OPERANDS_MAKETEXELAVAILABLE | spv::IMAGE_OPERANDS_NONPRIVATETEXEL)
                != 0);
        if let Some(sample) = ops.sample {
            let s = self.get_val(blk, sample)?.as_components()?[0];
            coords.push(self.ensure_vgpr(blk, s));
        }
        let comps: Vec<Val> = self
            .get_val(blk, texel_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let width = comps.len().clamp(1, 4);
        let dmask = (1u8 << width) - 1;
        let data = if width == 1 {
            comps[0]
        } else {
            self.func.emit(
                blk,
                ValInfo::vgpr(width as u8),
                Op::Combine(comps[..width].to_vec()),
            )
        };
        self.func.emit_void(
            blk,
            Op::ImageStore {
                rsrc,
                coords,
                data,
                dim,
                dmask,
                coherent,
            },
        );
        Ok(())
    }
}

fn address_count(dim: u8) -> usize {
    match dim {
        0 => 1,
        1 | 4 | 6 => 2,
        _ => 3,
    }
}
