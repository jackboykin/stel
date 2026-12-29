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
    /// The address's change across a pixel, then down one.
    grad: Option<[u32; 2]>,
    offset: Option<u32>,
    /// An offset for each texel of a gather.
    offsets: Option<u32>,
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
/// The sample instructions are five to a family, one for each way the
/// level is found: the plain family, then the one that compares, the one
/// that takes an offset, and the one that does both.
const FAMILY: u32 = d::OP_IMAGE_SAMPLE_C - d::OP_IMAGE_SAMPLE;

#[derive(Debug, Clone)]
pub(super) enum Texel {
    Image {
        rsrc: Val,
        dim: u8,
        coords: Vec<Val>,
    },
    Buffer {
        rsrc: Val,
        index: Val,
    },
}

impl Texel {
    pub(super) fn atomic(self, op: BufAtomic, data: Val) -> Op {
        match self {
            Texel::Image { rsrc, dim, coords } => Op::ImageAtomic {
                op,
                rsrc,
                coords,
                data,
                dim,
            },
            Texel::Buffer { rsrc, index } => Op::BufferAtomic {
                op,
                rsrc,
                voff: Some(index),
                indexed: true,
                data,
                offset: 0,
            },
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

impl Image {
    /// The components an offset or a gradient moves: never the layer.
    fn moving_count(&self) -> usize {
        match self.dim {
            0 | 4 => 1,
            1 | 5 | 6 | 7 => 2,
            _ => 3,
        }
    }

    fn address_count(&self) -> usize {
        self.moving_count() + usize::from(self.arrayed)
    }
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
            spv::OPIMAGEGATHER | spv::OPIMAGEDREFGATHER => self.image_gather(blk, inst),
            spv::OPIMAGEQUERYLOD => self.image_query_lod(blk, inst),
            spv::OPIMAGEQUERYSAMPLES => self.image_query_samples(blk, inst),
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
            grad: match take(spv::IMAGE_OPERANDS_GRAD)? {
                Some(across) => take(spv::IMAGE_OPERANDS_GRAD)?.map(|down| [across, down]),
                None => None,
            },
            offset: take(OFFSET)?,
            offsets: take(spv::IMAGE_OPERANDS_CONSTOFFSETS)?,
            sample: take(spv::IMAGE_OPERANDS_SAMPLE)?,
        })
    }

    /// Where a direction lands on a cube, as the card takes it: across and
    /// down the face it meets, each from 1 to 2, then the face's number.
    /// The face is z's if no axis is longer, else y's if x is not longer;
    /// the across and down axes of each are OpenGL's table of cube faces.
    /// With them, how each of `grads`, a change of the direction, moves
    /// the place on the face: across, then down.
    fn cube_coords(
        &mut self,
        blk: BlockId,
        [x, y, z]: [Val; 3],
        grads: &[[Val; 3]],
    ) -> (Vec<Val>, Vec<Val>) {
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
        // One of three by the face's axis: z's, y's or x's.
        let of = |this: &mut Self, z, y, x| {
            let xy = pick(this, CmpOp::GeF, ay, ax, y, x);
            pick(this, CmpOp::GeF, az, longer_xy, z, xy)
        };
        let major = of(self, z, y, x);
        let minus_one = k(self, -1.0);
        let sign = pick(self, CmpOp::LtF, major, zero, minus_one, one);
        // A direction's part along the face's axis, across it and down it.
        // Each is linear, so a change of the direction goes the same way.
        let along = |this: &mut Self, [x, y, z]: [Val; 3]| {
            let major = of(this, z, y, x);
            this.bin(blk, V, BinOp::MulF, sign, major)
        };
        let on_face = |this: &mut Self, [x, y, z]: [Val; 3]| {
            let signed_x = this.bin(blk, V, BinOp::MulF, sign, x);
            let signed_z = this.bin(blk, V, BinOp::MulF, sign, z);
            let minus_y = un(this, UnOp::NegF, y);
            let minus_signed_z = un(this, UnOp::NegF, signed_z);
            [
                of(this, signed_x, x, minus_signed_z),
                of(this, minus_y, signed_z, minus_y),
            ]
        };
        let four = k(self, 4.0);
        let pair = of(self, four, two, zero);
        let odd = pick(self, CmpOp::LtF, major, zero, one, zero);
        let face = self.bin(blk, V, BinOp::AddF, pair, odd);
        let length = along(self, [x, y, z]);
        let twice = self.bin(blk, V, BinOp::MulF, length, two);
        let scale = un(self, UnOp::Rcp, twice);
        // From the face's middle, -1/2 to 1/2.
        let place = on_face(self, [x, y, z]).map(|c| self.bin(blk, V, BinOp::MulF, c, scale));
        // The place is p / 2m for a part p on the face and m along its
        // axis, so it moves by (dp - 2 place dm) / 2m.
        let mut moves = Vec::new();
        for &grad in grads {
            let along = along(self, grad);
            let twice = self.bin(blk, V, BinOp::MulF, along, two);
            let on_face = on_face(self, grad);
            for (part, place) in on_face.into_iter().zip(place) {
                let drawn = self.bin(blk, V, BinOp::MulF, place, twice);
                let rest = self.bin(blk, V, BinOp::SubF, part, drawn);
                moves.push(self.bin(blk, V, BinOp::MulF, rest, scale));
            }
        }
        // Hardware cube sampling expects face coordinates in [1, 2], subtracting
        // 1 internally so the exponent stays uniform across the face (`ac_nir_lower_tex_coords.c`).
        let middle = k(self, 1.5);
        let [across, down] = place.map(|c| self.bin(blk, V, BinOp::AddF, c, middle));
        (Vec::from([across, down, face]), moves)
    }

    /// Fold a cube direction (and optional cube-array layer) into the card's
    /// cube coordinates `(s, t, face_or_layer)`. Hardware `SQ_RSRC_IMG_CUBE`
    /// keeps the face in the low 3 bits and the cube slice above them
    /// (`roundEven(layer) * 8 + face`).
    fn cube_address(
        &mut self,
        blk: BlockId,
        coords: &[Val],
        arrayed: bool,
        grads: &[[Val; 3]],
    ) -> (Vec<Val>, Vec<Val>) {
        let (mut out, moves) = self.cube_coords(blk, [coords[0], coords[1], coords[2]], grads);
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
        (out, moves)
    }

    /// A sample of `op` at `addresses`, in the card's order, of `img` as an
    /// image of `dim`. Its
    /// instruction names four registers; past them the addresses run on
    /// from the fourth, so the fourth and the rest are made one value.
    fn sample(
        &mut self,
        blk: BlockId,
        op: u32,
        (img, dim): (&Image, u8),
        mut addresses: Vec<Val>,
        dmask: u8,
        results: u8,
    ) -> Result<Val, CompileError> {
        let samp = (img.sampler)
            .ok_or_else(|| CompileError::new("a sample of an image with no sampler"))?;
        if addresses.len() > 4 {
            let rest = addresses.split_off(3);
            let wide = ValInfo::vgpr(rest.len() as u8);
            addresses.push(self.func.emit(blk, wide, Op::Combine(rest)));
        }
        let op = Op::ImageSample {
            op,
            rsrc: img.rsrc,
            samp,
            coords: addresses,
            dim,
            dmask,
        };
        Ok(self.func.emit(blk, ValInfo::vgpr(results), op))
    }

    fn offset_vals(&mut self, blk: BlockId, id: u32, n: usize) -> Result<Vec<Val>, CompileError> {
        let step = if self.is_int64_id(id) { 2 } else { 1 };
        let all = self.get_val(blk, id)?.as_components()?;
        if all.len() < n * step {
            return Err(CompileError::new(format!(
                "an image offset of {} components where {n} are needed",
                all.len() / step
            )));
        }
        Ok((0..n)
            .map(|i| self.ensure_vgpr(blk, all[i * step]))
            .collect())
    }

    /// An offset in texels as the card takes it: six bits of each of its
    /// `n` components, a byte apart (`aco_select_nir.cpp`, `pack_const`).
    fn packed_offset(&mut self, blk: BlockId, id: u32, n: usize) -> Result<Val, CompileError> {
        let step = if self.is_int64_id(id) { 2 } else { 1 };
        if let Some(words) = self.spv.const_words(id) {
            let lows: Vec<u32> = words.iter().step_by(step).take(n).copied().collect();
            let packed = self.emit_const_s(blk, pack_offset(&lows));
            return Ok(self.ensure_vgpr(blk, packed));
        }
        let six = self.emit_const_s(blk, 0x3f);
        let mut packed = None;
        for (i, c) in self.offset_vals(blk, id, n)?.into_iter().enumerate() {
            let mut part = self.bin(blk, ValInfo::V1, BinOp::And, c, six);
            if i > 0 {
                let by = self.emit_const_s(blk, 8 * i as u32);
                part = self.bin(blk, ValInfo::V1, BinOp::Shl, part, by);
            }
            packed = Some(match packed {
                Some(all) => self.bin(blk, ValInfo::V1, BinOp::Or, all, part),
                None => part,
            });
        }
        packed.ok_or_else(|| CompileError::new("an offset of no components"))
    }

    /// Every sample with a sampler's filter. The card has one instruction
    /// for each way the level is found, and that family again for a value
    /// to compare with, for an offset, and for both; the addresses are in
    /// its order: the offset, the bias, the value to compare, how the
    /// coordinates change, the coordinates, the level.
    fn image_sample(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "an image sample";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        let coord_id = need_op(&inst.operands, 1, what)?;
        let n = img.address_count();
        // The eight samples are numbered by what each is: one bit for a
        // level that is given, one for a value to compare, one for an
        // address that is projected.
        let kind = match inst.opcode.checked_sub(spv::OPIMAGESAMPLEIMPLICITLOD) {
            Some(kind @ 0..8) => kind,
            _ => return Err(CompileError::new("an image instruction that is no sample")),
        };
        let [implicit, compared, projected] = [kind & 1 == 0, kind & 2 != 0, kind & 4 != 0];
        let takes =
            spv::IMAGE_OPERANDS_BIAS | spv::IMAGE_OPERANDS_LOD | spv::IMAGE_OPERANDS_GRAD | OFFSET;
        let ops = Self::image_operands(inst, 2 + usize::from(compared), takes, "a sample")?;
        let all = self.coords(blk, coord_id, n + usize::from(projected))?;
        // A projected address, and the value compared with it, are divided
        // by the component after the address's last.
        let rcp = projected.then(|| self.func.emit(blk, ValInfo::V1, Op::Un(UnOp::Rcp, all[n])));
        let project = |this: &mut Self, c: Val| match rcp {
            Some(rcp) => this.bin(blk, ValInfo::V1, BinOp::MulF, c, rcp),
            None => c,
        };
        let mut coords: Vec<Val> = all[..n].iter().map(|&c| project(self, c)).collect();
        let compare = match compared {
            true => {
                let with = self
                    .get_val(blk, need_op(&inst.operands, 2, what)?)?
                    .first()?;
                let with = self.ensure_vgpr(blk, with);
                Some(project(self, with))
            }
            false => None,
        };
        let changing = img.moving_count();
        let mut grads = Vec::new();
        for id in ops.grad.iter().flatten() {
            grads.push(self.coords(blk, *id, changing)?);
        }
        let mut moves = grads.concat();
        if img.dim == CUBE {
            let grads: Vec<[Val; 3]> = grads.iter().map(|g| [g[0], g[1], g[2]]).collect();
            (coords, moves) = self.cube_address(blk, &coords, img.arrayed, &grads);
        }
        let offset = match ops.offset {
            Some(_) if img.dim == CUBE => {
                return Err(CompileError::new("an offset on a sample of a cube"));
            }
            Some(id) => Some(self.packed_offset(blk, id, changing)?),
            None => None,
        };
        let (mut bias, mut level) = (None, None);
        let plain = match (implicit, ops.bias, ops.lod) {
            (true, _, None) if !self.whole_quads => {
                return Err(CompileError::new(
                    "implicit-lod sampling outside a pixel shader running in whole quads",
                ));
            }
            // Implicit derivatives read the quad's other lanes.
            (true, None, None) => d::OP_IMAGE_SAMPLE,
            (true, Some(by), None) => {
                let b = self.get_val(blk, by)?.first()?;
                bias = Some(self.ensure_vgpr(blk, b));
                d::OP_IMAGE_SAMPLE_B
            }
            // A level of 0.0 is the sample with no lod.
            (false, None, Some(lod)) if self.known(lod) == Some(0) => d::OP_IMAGE_SAMPLE_LZ,
            (false, None, Some(lod)) => {
                let l = self.get_val(blk, lod)?.first()?;
                level = Some(self.ensure_vgpr(blk, l));
                d::OP_IMAGE_SAMPLE_L
            }
            (false, None, None) if ops.grad.is_some() => d::OP_IMAGE_SAMPLE_D,
            _ => {
                return Err(CompileError::new(format!(
                    "image operands {:#x} on a sample are not supported",
                    ops.mask
                )));
            }
        };
        if plain != d::OP_IMAGE_SAMPLE_D {
            moves.clear();
        }
        let family = u32::from(compared) + 2 * u32::from(offset.is_some());
        let op = plain + FAMILY * family;
        let addresses: Vec<Val> = (offset.into_iter())
            .chain(bias)
            .chain(compare)
            .chain(moves)
            .chain(coords)
            .chain(level)
            .collect();
        // What is compared comes back as one value, how much of it passed.
        if compared {
            let passed = self.sample(blk, op, (&img, img.dim), addresses, 0x1, 1)?;
            self.set_val(res, LoweredVal::Scalar(passed));
            return Ok(());
        }
        let texel = self.sample(blk, op, (&img, img.dim), addresses, 0xf, 4)?;
        self.texel(blk, res, texel);
        Ok(())
    }

    /// The four texels a linear filter would weigh, of one component or
    /// each compared with a value. Its addresses are a sample's: the
    /// offset, the value to compare, the coordinates.
    fn image_gather(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "a gather";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        if !matches!(img.dim, 1 | CUBE | 5) {
            return Err(CompileError::new(format!(
                "a gather of an image of dimension {}",
                img.dim
            )));
        }
        let coord_id = need_op(&inst.operands, 1, what)?;
        let third = need_op(&inst.operands, 2, what)?;
        // What is compared is the image's one component.
        let (compare, comp) = match inst.opcode {
            spv::OPIMAGEDREFGATHER => {
                let with = self.get_val(blk, third)?.first()?;
                (Some(self.ensure_vgpr(blk, with)), 0)
            }
            _ => match self.known(third).filter(|&c| c < 4) {
                Some(comp) => (None, comp),
                None => {
                    return Err(CompileError::new(
                        "a gather's component is not a constant 0..3",
                    ));
                }
            },
        };
        let takes = OFFSET | spv::IMAGE_OPERANDS_CONSTOFFSETS;
        let ops = Self::image_operands(inst, 3, takes, what)?;
        let mut coords = self.coords(blk, coord_id, img.address_count())?;
        if img.dim == CUBE {
            coords = self.cube_address(blk, &coords, img.arrayed, &[]).0;
        }
        if img.dim == CUBE && ops.mask & takes != 0 {
            return Err(CompileError::new("an offset on a gather of a cube"));
        }
        // An offset for each texel is a gather for each, whose last texel
        // is the one at its offset (`nir_lower_tex`, `lower_tg4_offsets`).
        let each: Vec<Val> = match ops.offsets.map(|id| self.spv.const_words(id)) {
            Some(Some(words)) if words.len() == 8 => {
                let pair = words.chunks(2).map(pack_offset);
                pair.map(|k| self.emit_const_s(blk, k)).collect()
            }
            Some(_) => return Err(CompileError::new("a gather's offsets are no four pairs")),
            None => Vec::new(),
        };
        let one = match ops.offset {
            Some(id) => Some(self.packed_offset(blk, id, img.moving_count())?),
            None => None,
        };
        let op = match (compare.is_some(), one.is_some() || !each.is_empty()) {
            (false, false) => d::OP_IMAGE_GATHER4_LZ,
            (true, false) => d::OP_IMAGE_GATHER4_C_LZ,
            (false, true) => d::OP_IMAGE_GATHER4_LZ_O,
            (true, true) => d::OP_IMAGE_GATHER4_C_LZ_O,
        };
        let of = (&img, img.dim);
        let gather = |this: &mut Self, offset: Option<Val>| {
            let at = offset
                .into_iter()
                .chain(compare)
                .chain(coords.iter().copied());
            this.sample(blk, op, of, at.collect(), 1u8 << comp, 4)
        };
        if each.is_empty() {
            let texel = gather(self, one)?;
            self.texel(blk, res, texel);
            return Ok(());
        }
        let mut texels = Vec::with_capacity(4);
        for offset in each {
            let offset = self.ensure_vgpr(blk, offset);
            let four = gather(self, Some(offset))?;
            texels.push(self.func.emit(blk, ValInfo::V1, Op::Extract(four, 3)));
        }
        self.set_val(res, LoweredVal::Vec(texels));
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
        if !self.whole_quads {
            return Err(CompileError::new(
                "a level query outside a pixel shader running in whole quads",
            ));
        }
        let coord_id = need_op(&inst.operands, 1, what)?;
        let (dim, coords) = match img.dim {
            CUBE => {
                let all = self.coords(blk, coord_id, 3)?;
                let (mut on_face, _) = self.cube_coords(blk, [all[0], all[1], all[2]], &[]);
                on_face.truncate(2);
                (1, on_face)
            }
            dim => {
                let layerless = if matches!(dim, 4 | 5) { dim - 4 } else { dim };
                (layerless, self.coords(blk, coord_id, img.moving_count())?)
            }
        };
        let got = self.sample(blk, d::OP_IMAGE_GET_LOD, (&img, dim), coords, 0b11, 2)?;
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
            img.address_count(),
        )?;
        let takes = OFFSET | spv::IMAGE_OPERANDS_LOD | spv::IMAGE_OPERANDS_SAMPLE;
        let ops = Self::image_operands(inst, 2, takes, "a fetch")?;
        if let Some(offset) = ops.offset {
            // A fetch names whole texels, so its offset is a sum.
            let by = self.offset_vals(blk, offset, img.moving_count())?;
            for (c, o) in coords.iter_mut().zip(by) {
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
            (_, 1 | 4 | 6, _) | (_, CUBE, false) => 0b0011,
            (_, 2 | 5 | 7, _) | (_, CUBE, true) => 0b0111,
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

    fn image_query_samples(&mut self, blk: BlockId, inst: &SpvInst) -> Result<(), CompileError> {
        let what = "OpImageQuerySamples";
        let res = need_result(inst, what)?;
        let img = self.image(blk, need_op(&inst.operands, 0, what)?)?;
        // Bits 15 to 19 hold the log2 of the samples. The top bit is set for a
        // multisampled image, and clear for a null one, which has none.
        let word = (self.func).emit(blk, ValInfo::S1, Op::Extract(img.rsrc, 3));
        let there = self.bits_of(blk, word, 31, 1);
        let log2 = self.bits_of(blk, word, 15, 5);
        let samples = self.bin(blk, ValInfo::S1, BinOp::Shl, there, log2);
        self.set_val(res, LoweredVal::Scalar(samples));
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
        let texel = match self.resolve_ptr(blk, img_id)? {
            Ptr::TexelBuffer { rsrc, .. } => {
                let index = self.coords(blk, coord_id, 1)?[0];
                Texel::Buffer { rsrc, index }
            }
            Ptr::Image { rsrc, dim, .. } => {
                let coords = self.get_val(blk, coord_id)?.as_components()?;
                let mut coords: Vec<Val> = (coords.into_iter())
                    .map(|c| self.ensure_vgpr(blk, c))
                    .collect();
                if matches!(dim, 6 | 7) {
                    let s = self.get_val(blk, sample_id)?.as_scalar()?;
                    coords.push(self.ensure_vgpr(blk, s));
                }
                let dim = if dim == CUBE { 5 } else { dim };
                Texel::Image { rsrc, dim, coords }
            }
            _ => {
                return Err(CompileError::new(
                    "OpImageTexelPointer into what is no image with texels of its own",
                ));
            }
        };
        self.set_val(res, LoweredVal::Ptr(Ptr::Texel(texel)));
        Ok(())
    }

    pub(super) fn texel_load(&mut self, blk: BlockId, texel: Texel) -> Val {
        let Texel::Image { rsrc, dim, coords } = texel else {
            let none = self.emit_const_s(blk, 0);
            let none = self.ensure_vgpr(blk, none);
            return self.held_before(blk, BufAtomic::Or, texel.atomic(BufAtomic::Or, none));
        };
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
        let data = self.ensure_vgpr(blk, data);
        let Texel::Image { rsrc, dim, coords } = texel else {
            self.held_before(blk, BufAtomic::Swap, texel.atomic(BufAtomic::Swap, data));
            return;
        };
        let store = Op::ImageStore {
            rsrc,
            coords,
            data,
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

/// A constant offset as the card takes it: six bits of each component, a
/// byte apart (`aco_select_nir.cpp`, `pack_const`).
fn pack_offset(words: &[u32]) -> u32 {
    let each = words.iter().enumerate();
    each.fold(0, |k, (i, &w)| k | (w & 0x3f) << (8 * i))
}
