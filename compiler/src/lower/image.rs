use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, Ptr, need_op, need_result, need_ty};
use crate::gfx12::isa_defs as d;
use crate::ir::{BinOp, BlockId, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvInst;
use crate::spirv_defs as spv;

struct Image {
    rsrc: Val,
    sampler: Option<Val>,
    dim: u8,
    coherent: bool,
}

impl LowerCtx<'_> {
    pub(super) fn lower_image(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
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

    fn image_operands(inst: &SpvInst, at: usize) -> (u32, &[u32]) {
        match inst.operands.get(at) {
            Some(&mask) => (mask, &inst.operands[at + 1..]),
            None => (0, &[]),
        }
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
        let (mask, values) = Self::image_operands(inst, 2);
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
        let op = match (implicit, mask) {
            // Implicit derivatives read the quad's other lanes.
            (true, 0) if self.whole_quads => d::OP_IMAGE_SAMPLE,
            (true, 0) => {
                return Err(CompileError::new(
                    "implicit-lod sampling outside a pixel shader running in whole quads",
                ));
            }
            (false, spv::IMAGE_OPERANDS_LOD) => {
                let lod = values[0];
                match self.spv.const_u32(lod) {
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
                    "image operands {mask:#x} on a sample are not supported"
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

    fn image_fetch(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let res = need_result(inst, "OpImageFetch")?;
        let img = self.image(blk, need_op(&inst.operands, 0, "OpImageFetch")?)?;
        let mut coords = self.coords(
            blk,
            need_op(&inst.operands, 1, "OpImageFetch")?,
            address_count(img.dim),
        )?;
        let (mask, values) = Self::image_operands(inst, 2);
        let op = match mask {
            0 => d::OP_IMAGE_LOAD,
            spv::IMAGE_OPERANDS_LOD if self.spv.const_u32(values[0]) == Some(0) => d::OP_IMAGE_LOAD,
            spv::IMAGE_OPERANDS_LOD => {
                let l = self.get_val(blk, values[0])?.as_components()?[0];
                coords.push(self.ensure_vgpr(blk, l));
                d::OP_IMAGE_LOAD_MIP
            }
            _ => {
                return Err(CompileError::new(format!(
                    "image operands {mask:#x} on a fetch are not supported"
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
        let coords: Vec<Val> = raw_coords
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
        let width = self.scalar_component_count(res_ty)?;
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
        let coords: Vec<Val> = self
            .get_val(blk, coord_id)?
            .as_components()?
            .into_iter()
            .map(|c| self.ensure_vgpr(blk, c))
            .collect();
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
        1 | 4 => 2,
        _ => 3,
    }
}
