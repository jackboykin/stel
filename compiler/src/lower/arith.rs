use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, need_op, need_result, unsupported};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;
use crate::spirv_operands::{OpShape, op_shape};

impl LowerCtx<'_> {
    pub(super) fn un(&mut self, blk: BlockId, info: ValInfo, op: UnOp, a: Val) -> Val {
        self.func.emit(blk, info, Op::Un(op, a))
    }

    pub(super) fn bin(&mut self, blk: BlockId, info: ValInfo, op: BinOp, a: Val, b: Val) -> Val {
        self.func.emit(blk, info, Op::Bin(op, a, b))
    }

    pub(super) fn select(
        &mut self,
        blk: BlockId,
        info: ValInfo,
        cond: Val,
        if_true: Val,
        if_false: Val,
    ) -> Val {
        let op = Op::Select {
            cond,
            if_true,
            if_false,
        };
        self.func.emit(blk, info, op)
    }

    fn opposite(&mut self, blk: BlockId, x: Val) -> Val {
        let (x, info) = match self.func.info(x).bank {
            Bank::Vcc => return self.un(blk, ValInfo::VCC, UnOp::Not, x),
            Bank::Vgpr => (x, ValInfo::VCC),
            Bank::Sgpr | Bank::Scc => (self.ensure_bank(blk, x, Bank::Sgpr), ValInfo::SCC),
        };
        let zero = self.emit_const_s(blk, 0);
        self.func.emit(blk, info, Op::Cmp(CmpOp::EqU32, x, zero))
    }

    pub(super) fn lower_bin_elem(
        &mut self,
        blk: BlockId,
        op: u16,
        a: Val,
        b: Val,
    ) -> Result<Val, CompileError> {
        const V: ValInfo = ValInfo::V1;
        let div = self.is_divergent_bin(a, b);
        let int = if div { V } else { ValInfo::S1 };
        let direct = match op {
            spv::OPIADD => Some((int, BinOp::Add)),
            spv::OPISUB => Some((int, BinOp::Sub)),
            spv::OPIMUL => Some((int, BinOp::Mul)),
            spv::OPBITWISEAND => Some((int, BinOp::And)),
            spv::OPBITWISEOR => Some((int, BinOp::Or)),
            spv::OPBITWISEXOR => Some((int, BinOp::Xor)),
            spv::OPSHIFTLEFTLOGICAL => Some((int, BinOp::Shl)),
            spv::OPSHIFTRIGHTLOGICAL => Some((int, BinOp::Lshr)),
            spv::OPSHIFTRIGHTARITHMETIC => Some((int, BinOp::Ashr)),
            spv::OPFADD => Some((V, BinOp::AddF)),
            spv::OPFSUB => Some((V, BinOp::SubF)),
            spv::OPFMUL => Some((V, BinOp::MulF)),
            _ => None,
        };
        if let Some((info, bop)) = direct {
            return Ok(self.bin(blk, info, bop, a, b));
        }
        let int_cmp = match op {
            spv::OPIEQUAL => Some(CmpOp::EqU32),
            spv::OPINOTEQUAL => Some(CmpOp::NeU32),
            spv::OPULESSTHAN => Some(CmpOp::LtU32),
            spv::OPULESSTHANEQUAL => Some(CmpOp::LeU32),
            spv::OPUGREATERTHAN => Some(CmpOp::GtU32),
            spv::OPUGREATERTHANEQUAL => Some(CmpOp::GeU32),
            spv::OPSLESSTHAN => Some(CmpOp::LtI32),
            spv::OPSLESSTHANEQUAL => Some(CmpOp::LeI32),
            spv::OPSGREATERTHAN => Some(CmpOp::GtI32),
            spv::OPSGREATERTHANEQUAL => Some(CmpOp::GeI32),
            _ => None,
        };
        let float_cmp = match op {
            spv::OPFORDEQUAL => Some(CmpOp::EqF32),
            spv::OPFORDNOTEQUAL => Some(CmpOp::NeF32),
            spv::OPFORDLESSTHAN => Some(CmpOp::LtF32),
            spv::OPFORDLESSTHANEQUAL => Some(CmpOp::LeF32),
            spv::OPFORDGREATERTHAN => Some(CmpOp::GtF32),
            spv::OPFORDGREATERTHANEQUAL => Some(CmpOp::GeF32),
            spv::OPFUNORDEQUAL => Some(CmpOp::UnordEqF32),
            spv::OPFUNORDNOTEQUAL => Some(CmpOp::UnordNeF32),
            spv::OPFUNORDLESSTHAN => Some(CmpOp::UnordLtF32),
            spv::OPFUNORDLESSTHANEQUAL => Some(CmpOp::UnordLeF32),
            spv::OPFUNORDGREATERTHAN => Some(CmpOp::UnordGtF32),
            spv::OPFUNORDGREATERTHANEQUAL => Some(CmpOp::UnordGeF32),
            _ => None,
        };
        let res = match op {
            spv::OPFDIV => {
                let rcp = self.un(blk, V, UnOp::Rcp, b);
                self.bin(blk, V, BinOp::MulF, a, rcp)
            }
            // a - b * floor(a / b), as SPIR-V defines it: the remainder
            // takes the sign of b. The quotient is a times b's reciprocal,
            // as a division is.
            spv::OPFREM => {
                let rcp = self.un(blk, V, UnOp::Rcp, b);
                let q = self.bin(blk, V, BinOp::MulF, a, rcp);
                let whole = self.un(blk, V, UnOp::Trunc, q);
                let taken = self.bin(blk, V, BinOp::MulF, b, whole);
                self.bin(blk, V, BinOp::SubF, a, taken)
            }
            spv::OPFMOD => {
                let rcp = self.un(blk, V, UnOp::Rcp, b);
                let q = self.bin(blk, V, BinOp::MulF, a, rcp);
                let whole = self.un(blk, V, UnOp::Floor, q);
                let taken = self.bin(blk, V, BinOp::MulF, b, whole);
                self.bin(blk, V, BinOp::SubF, a, taken)
            }
            spv::OPLOGICALAND | spv::OPLOGICALOR | spv::OPLOGICALEQUAL | spv::OPLOGICALNOTEQUAL => {
                let bop = match op {
                    spv::OPLOGICALAND => BinOp::And,
                    spv::OPLOGICALOR => BinOp::Or,
                    _ => BinOp::Xor,
                };
                let per_lane = |v| matches!(self.func.info(v).bank, Bank::Vcc | Bank::Vgpr);
                let met = if per_lane(a) || per_lane(b) {
                    let va = self.ensure_vcc(blk, a);
                    let vb = self.ensure_vcc(blk, b);
                    self.bin(blk, ValInfo::VCC, bop, va, vb)
                } else {
                    let sa = self.ensure_bank(blk, a, Bank::Sgpr);
                    let sb = self.ensure_bank(blk, b, Bank::Sgpr);
                    self.bin(blk, ValInfo::S1, bop, sa, sb)
                };
                match op {
                    spv::OPLOGICALEQUAL => self.opposite(blk, met),
                    _ => met,
                }
            }
            spv::OPUDIV => {
                // Exact for every b != 0:
                // 1) `r = floor(rcp(b) * (2^32 - 2048))` keeps `b * r <= 2^32` even with the
                //    u32 to f32 conversion rounding down and `v_rcp_f32` one ulp off.
                // 2) One integer Newton step: `e = -b*r (mod 2^32); r += mul_hi(r, e)`.
                // 3) `q = mul_hi(a, r)` is then at most 2 below the quotient, which two
                //    steps of `if rem >= b { q += 1; rem -= b }` recover.
                let bf = self.un(blk, V, UnOp::CvtF32U32, b);
                let rcp = self.un(blk, V, UnOp::Rcp, bf);
                let scale = self.emit_const_s(blk, 0x4f7f_fff8);
                let rf = self.bin(blk, V, BinOp::MulF, rcp, scale);
                let r0 = self.un(blk, V, UnOp::CvtU32F32, rf);
                let br = self.bin(blk, V, BinOp::Mul, b, r0);
                let zero = self.emit_const_s(blk, 0);
                let err = self.bin(blk, V, BinOp::Sub, zero, br);
                let corr = self.bin(blk, V, BinOp::MulHiU, r0, err);
                let r1 = self.bin(blk, V, BinOp::Add, r0, corr);
                let q0 = self.bin(blk, V, BinOp::MulHiU, a, r1);
                let qb = self.bin(blk, V, BinOp::Mul, q0, b);
                let rem0 = self.bin(blk, V, BinOp::Sub, a, qb);
                let one = self.emit_const_s(blk, 1);

                let ge1 = self
                    .func
                    .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::GeU32, rem0, b));
                let q1_inc = self.bin(blk, V, BinOp::Add, q0, one);
                let q1 = self.select(blk, V, ge1, q1_inc, q0);
                let rem1_dec = self.bin(blk, V, BinOp::Sub, rem0, b);
                let rem1 = self.select(blk, V, ge1, rem1_dec, rem0);

                let ge2 = self
                    .func
                    .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::GeU32, rem1, b));
                let q2_inc = self.bin(blk, V, BinOp::Add, q1, one);
                self.select(blk, V, ge2, q2_inc, q1)
            }
            spv::OPUMOD => {
                let q = self.lower_bin_elem(blk, spv::OPUDIV, a, b)?;
                let qb = self.bin(blk, V, BinOp::Mul, q, b);
                self.bin(blk, V, BinOp::Sub, a, qb)
            }
            spv::OPSDIV | spv::OPSREM | spv::OPSMOD => {
                let top = self.emit_const_s(blk, 31);
                let sa = self.bin(blk, V, BinOp::Ashr, a, top);
                let sb = self.bin(blk, V, BinOp::Ashr, b, top);
                let ua = self.negated_where(blk, a, sa);
                let ub = self.negated_where(blk, b, sb);
                let q = self.lower_bin_elem(blk, spv::OPUDIV, ua, ub)?;
                if op == spv::OPSDIV {
                    let differ = self.bin(blk, V, BinOp::Xor, sa, sb);
                    return Ok(self.negated_where(blk, q, differ));
                }
                let qb = self.bin(blk, V, BinOp::Mul, q, ub);
                let left = self.bin(blk, V, BinOp::Sub, ua, qb);
                let rem = self.negated_where(blk, left, sa);
                if op == spv::OPSREM {
                    return Ok(rem);
                }
                let zero = self.emit_const_s(blk, 0);
                let signs = self.bin(blk, V, BinOp::Xor, rem, b);
                let cmp = |c, x| Op::Cmp(c, x, zero);
                let some = self.func.emit(blk, ValInfo::VCC, cmp(CmpOp::NeU32, rem));
                let differ = self.func.emit(blk, ValInfo::VCC, cmp(CmpOp::LtI32, signs));
                let moves = self.bin(blk, ValInfo::VCC, BinOp::And, some, differ);
                let moved = self.bin(blk, V, BinOp::Add, rem, b);
                self.select(blk, V, moves, moved, rem)
            }
            _ => match (int_cmp, float_cmp) {
                (Some(c), _) if !div => self.func.emit(blk, ValInfo::SCC, Op::Cmp(c, a, b)),
                (Some(c), _) | (None, Some(c)) => {
                    self.func.emit(blk, ValInfo::VCC, Op::Cmp(c, a, b))
                }
                (None, None) => return Err(unsupported(op)),
            },
        };
        Ok(res)
    }

    fn negated_where(&mut self, blk: BlockId, x: Val, sign: Val) -> Val {
        let flipped = self.bin(blk, ValInfo::V1, BinOp::Xor, x, sign);
        self.bin(blk, ValInfo::V1, BinOp::Sub, flipped, sign)
    }

    pub(super) fn lower_alu(
        &mut self,
        blk: BlockId,
        op: u16,
        operands: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        const V: ValInfo = ValInfo::V1;
        match op {
            spv::OPDOT => {
                let a = self.get_val(blk, need_op(operands, 0, "OpDot")?)?;
                let b = self.get_val(blk, need_op(operands, 1, "OpDot")?)?;
                let pairs = a.as_components()?.into_iter().zip(b.as_components()?);
                Ok(LoweredVal::Scalar(self.sum_of_products(blk, pairs)?))
            }
            spv::OPANY | spv::OPALL => {
                let join = if op == spv::OPANY {
                    spv::OPLOGICALOR
                } else {
                    spv::OPLOGICALAND
                };
                let x = self.get_val(blk, need_op(operands, 0, "OpAny or OpAll")?)?;
                let mut rest = x.as_components()?.into_iter();
                let first = rest
                    .next()
                    .ok_or_else(|| CompileError::new("OpAny or OpAll of no components"))?;
                let all =
                    rest.try_fold(first, |so_far, c| self.lower_bin_elem(blk, join, so_far, c))?;
                Ok(LoweredVal::Scalar(all))
            }
            spv::OPISNAN | spv::OPISINF => {
                let x = self.get_val(blk, need_op(operands, 0, "OpIsNan or OpIsInf")?)?;
                let mut out = Vec::new();
                for x in x.as_components()? {
                    let cmp = if op == spv::OPISNAN {
                        Op::Cmp(CmpOp::UnordNeF32, x, x)
                    } else {
                        let size = self.un(blk, V, UnOp::AbsF, x);
                        let infinity = self.emit_const_s(blk, f32::INFINITY.to_bits());
                        Op::Cmp(CmpOp::EqF32, size, infinity)
                    };
                    out.push(self.func.emit(blk, ValInfo::VCC, cmp));
                }
                Ok(LoweredVal::from_components(out))
            }
            spv::OPSNEGATE
            | spv::OPFNEGATE
            | spv::OPNOT
            | spv::OPBITCOUNT
            | spv::OPLOGICALNOT
            | spv::OPCONVERTSTOF
            | spv::OPCONVERTUTOF
            | spv::OPCONVERTFTOS
            | spv::OPCONVERTFTOU => {
                let x_id = need_op(operands, 0, "unary ALU")?;
                let xs = self.get_val(blk, x_id)?.as_components()?;
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    let bank = self.func.info(x).bank;
                    let int = if bank == Bank::Vgpr { V } else { ValInfo::S1 };
                    out.push(match op {
                        spv::OPSNEGATE => self.un(blk, int, UnOp::Neg, x),
                        spv::OPNOT => self.un(blk, int, UnOp::Not, x),
                        spv::OPBITCOUNT => self.un(blk, V, UnOp::BitCount, x),
                        spv::OPFNEGATE => self.un(blk, V, UnOp::NegF, x),
                        spv::OPCONVERTSTOF => self.un(blk, V, UnOp::CvtF32I32, x),
                        spv::OPCONVERTUTOF => self.un(blk, V, UnOp::CvtF32U32, x),
                        spv::OPCONVERTFTOS => self.un(blk, V, UnOp::CvtI32F32, x),
                        spv::OPCONVERTFTOU => self.un(blk, V, UnOp::CvtU32F32, x),
                        _ => self.opposite(blk, x),
                    });
                }
                Ok(LoweredVal::from_components(out))
            }
            spv::OPSELECT => {
                let c_id = need_op(operands, 0, "OpSelect")?;
                let t_id = need_op(operands, 1, "OpSelect")?;
                let f_id = need_op(operands, 2, "OpSelect")?;
                let conds = self.get_val(blk, c_id)?.as_components()?;
                let ts = self.get_val(blk, t_id)?.as_components()?;
                let fs = self.get_val(blk, f_id)?.as_components()?;
                if conds.is_empty() || fs.len() < ts.len() {
                    return Err(CompileError::new("OpSelect operand width mismatch"));
                }
                let mut out = Vec::with_capacity(ts.len());
                for i in 0..ts.len() {
                    let (c, t, f) = (conds[i.min(conds.len() - 1)], ts[i], fs[i]);
                    let bank = |v| self.func.info(v).bank;
                    out.push(
                        if bank(c) == Bank::Scc && bank(t) == Bank::Sgpr && bank(f) == Bank::Sgpr {
                            let c = self.scc_cond(blk, c)?;
                            self.select(blk, ValInfo::S1, c, t, f)
                        } else {
                            let vcc = self.ensure_vcc(blk, c);
                            let vf = self.ensure_vgpr(blk, f);
                            self.select(blk, V, vcc, t, vf)
                        },
                    );
                }
                Ok(LoweredVal::from_components(out))
            }
            spv::OPBITFIELDUEXTRACT | spv::OPBITFIELDSEXTRACT => {
                let base_id = need_op(operands, 0, "OpBitFieldExtract")?;
                let off_id = need_op(operands, 1, "OpBitFieldExtract")?;
                let cnt_id = need_op(operands, 2, "OpBitFieldExtract")?;
                let width = self
                    .known(cnt_id)
                    .ok_or_else(|| CompileError::new("dynamic bitfield count unsupported"))?;
                let base = self.get_val(blk, base_id)?.as_scalar()?;
                // The extract's offset field takes only a constant: a running
                // offset shifts the field down to bit 0 first.
                let (src, offset) = match self.known(off_id) {
                    Some(o) => (base, o as u8),
                    None => {
                        let off = self.get_val(blk, off_id)?.as_scalar()?;
                        let down = self.lower_bin_elem(blk, spv::OPSHIFTRIGHTLOGICAL, base, off)?;
                        (down, 0)
                    }
                };
                // The width field holds 0..=31. A field of all 32 bits
                // starts at 0 and is the value itself.
                if width >= 32 {
                    return Ok(LoweredVal::Scalar(src));
                }
                let width = width as u8;
                let unsigned = op == spv::OPBITFIELDUEXTRACT;
                let info = if unsigned && self.func.info(src).bank == Bank::Sgpr {
                    ValInfo::S1
                } else {
                    V
                };
                let bfe = if unsigned {
                    Op::BfeU32 { src, offset, width }
                } else {
                    Op::BfeI32 { src, offset, width }
                };
                Ok(LoweredVal::Scalar(self.func.emit(blk, info, bfe)))
            }
            _ => {
                let binary = |s: OpShape| s.prefix_len == 2 && s.prefix_ids == 0b11;
                if !op_shape(op).is_some_and(binary) {
                    return Err(unsupported(op));
                }
                if self.is_int64_id(operands[0]) {
                    return self.lower_alu64_pair(blk, op, operands);
                }
                let a = self.get_val(blk, operands[0])?.as_components()?;
                let b = self.get_val(blk, operands[1])?.as_components()?;
                let n = a.len().max(b.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let av = a[i.min(a.len() - 1)];
                    let bv = b[i.min(b.len() - 1)];
                    out.push(self.lower_bin_elem(blk, op, av, bv)?);
                }
                Ok(LoweredVal::from_components(out))
            }
        }
    }

    pub(super) fn lower_glsl450(
        &mut self,
        blk: BlockId,
        ext_op: u32,
        args: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        const V: ValInfo = ValInfo::V1;
        if let Some(out) = self.glsl_composed(blk, ext_op, args)? {
            return Ok(out);
        }
        let a = self.get_val(blk, args[0])?.as_components()?;
        match ext_op {
            spv::GLSL_STD_450_DETERMINANT => {
                return Ok(LoweredVal::Scalar(self.determinant(blk, &a)?));
            }
            spv::GLSL_STD_450_MATRIXINVERSE => {
                return Ok(LoweredVal::from_components(self.inverse(blk, &a)?));
            }
            _ => {}
        }
        let n = a.len();
        let mut out = Vec::with_capacity(n);
        let unary = match ext_op {
            spv::GLSL_STD_450_FABS => Some(UnOp::AbsF),
            spv::GLSL_STD_450_SABS => Some(UnOp::Abs),
            spv::GLSL_STD_450_FLOOR => Some(UnOp::Floor),
            spv::GLSL_STD_450_CEIL => Some(UnOp::Ceil),
            spv::GLSL_STD_450_TRUNC => Some(UnOp::Trunc),
            spv::GLSL_STD_450_ROUND | spv::GLSL_STD_450_ROUNDEVEN => Some(UnOp::Rndne),
            spv::GLSL_STD_450_SQRT => Some(UnOp::Sqrt),
            spv::GLSL_STD_450_INVERSESQRT => Some(UnOp::Rsq),
            spv::GLSL_STD_450_EXP2 => Some(UnOp::Exp2),
            spv::GLSL_STD_450_LOG2 => Some(UnOp::Log2),
            spv::GLSL_STD_450_SIN => Some(UnOp::Sin),
            spv::GLSL_STD_450_COS => Some(UnOp::Cos),
            _ => None,
        };
        // Float minimum and maximum are per lane; the integer ones are uniform when
        // both operands are. gfx12's float ones are IEEE's minimumNumber and
        // maximumNumber, which return the operand that is not NaN: that is
        // `NMin` and `NMax`, and one of the results `FMin` and `FMax` allow.
        let min_max = match ext_op {
            spv::GLSL_STD_450_FMIN | spv::GLSL_STD_450_NMIN => Some((BinOp::MinF, true)),
            spv::GLSL_STD_450_FMAX | spv::GLSL_STD_450_NMAX => Some((BinOp::MaxF, true)),
            spv::GLSL_STD_450_UMIN => Some((BinOp::MinU, false)),
            spv::GLSL_STD_450_UMAX => Some((BinOp::MaxU, false)),
            spv::GLSL_STD_450_SMIN => Some((BinOp::MinI, false)),
            spv::GLSL_STD_450_SMAX => Some((BinOp::MaxI, false)),
            _ => None,
        };
        let clamp = match ext_op {
            spv::GLSL_STD_450_FCLAMP | spv::GLSL_STD_450_NCLAMP => Some((BinOp::MaxF, BinOp::MinF)),
            spv::GLSL_STD_450_UCLAMP => Some((BinOp::MaxU, BinOp::MinU)),
            spv::GLSL_STD_450_SCLAMP => Some((BinOp::MaxI, BinOp::MinI)),
            _ => None,
        };
        if let Some(un) = unary {
            for mut x in a {
                if matches!(un, UnOp::Sin | UnOp::Cos) {
                    let inv_2pi =
                        self.emit_const_s(blk, (1.0f32 / core::f32::consts::TAU).to_bits());
                    x = self.bin(blk, V, BinOp::MulF, x, inv_2pi);
                }
                out.push(self.un(blk, V, un, x));
            }
        } else if let Some((bop, float)) = min_max {
            let b = self.get_val(blk, args[1])?.as_components()?;
            for i in 0..n {
                let (x, y) = (a[i], b[i.min(b.len() - 1)]);
                let per_lane = float || self.is_divergent_bin(x, y);
                let info = if per_lane { V } else { ValInfo::S1 };
                out.push(self.bin(blk, info, bop, x, y));
            }
        } else if let Some((max, min)) = clamp {
            let lo = self.get_val(blk, args[1])?.as_components()?;
            let hi = self.get_val(blk, args[2])?.as_components()?;
            for i in 0..n {
                let (x, l, h) = (a[i], lo[i.min(lo.len() - 1)], hi[i.min(hi.len() - 1)]);
                let t = self.bin(blk, V, max, x, l);
                out.push(self.bin(blk, V, min, t, h));
            }
        } else if ext_op == spv::GLSL_STD_450_FMA {
            let b = self.get_val(blk, args[1])?.as_components()?;
            let c = self.get_val(blk, args[2])?.as_components()?;
            for i in 0..n {
                let fma = Op::VFmaF32(a[i], b[i.min(b.len() - 1)], c[i.min(c.len() - 1)]);
                out.push(self.func.emit(blk, V, fma));
            }
        } else if ext_op == spv::GLSL_STD_450_FMIX {
            let y = self.get_val(blk, args[1])?.as_components()?;
            let t = self.get_val(blk, args[2])?.as_components()?;
            for i in 0..n {
                let (x, y, t) = (a[i], y[i.min(y.len() - 1)], t[i.min(t.len() - 1)]);
                let d = self.bin(blk, V, BinOp::SubF, y, x);
                out.push(self.func.emit(blk, V, Op::VFmaF32(d, t, x)));
            }
        } else if ext_op == spv::GLSL_STD_450_POW {
            // exp2(y * log2(x)): GLSL leaves x < 0, and x = 0 with y <= 0, undefined.
            let y = self.get_val(blk, args[1])?.as_components()?;
            for i in 0..n {
                let l = self.un(blk, V, UnOp::Log2, a[i]);
                let p = self.bin(blk, V, BinOp::MulF, y[i.min(y.len() - 1)], l);
                out.push(self.un(blk, V, UnOp::Exp2, p));
            }
        } else if ext_op == spv::GLSL_STD_450_FRACT {
            // x - floor(x), as GLSL.std.450 defines it: the card's own
            // fraction stops below one, which that does not for a small
            // negative x.
            for &x in &a {
                let whole = self.un(blk, V, UnOp::Floor, x);
                out.push(self.bin(blk, V, BinOp::SubF, x, whole));
            }
        } else if ext_op == spv::GLSL_STD_450_FSIGN {
            // 1.0 above zero, -1.0 below, and x itself otherwise: zeros keep
            // their sign and NaN stays NaN.
            let zero = self.emit_const_s(blk, 0);
            let one = self.emit_const_s(blk, 1.0f32.to_bits());
            let minus_one = self.emit_const_s(blk, (-1.0f32).to_bits());
            for &x in &a {
                let above = self
                    .func
                    .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::GtF32, x, zero));
                let below = self
                    .func
                    .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtF32, x, zero));
                let s = self.select(blk, V, below, minus_one, x);
                out.push(self.select(blk, V, above, one, s));
            }
        } else {
            return Err(CompileError::new(format!(
                "unsupported GLSL.std.450 op {ext_op}"
            )));
        }
        Ok(LoweredVal::from_components(out))
    }

    pub(super) fn lower_derivative(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<(), CompileError> {
        let res = need_result(inst, "a derivative")?;
        if !self.whole_quads {
            return Err(CompileError::new(
                "a derivative outside a pixel shader running in whole quads",
            ));
        }
        // ACO's quad permutes: the lane subtracted, then the lane spread. A
        // plain derivative is the coarse one.
        let (fine, x, y) = match inst.opcode {
            spv::OPDPDX | spv::OPDPDXCOARSE => (false, true, false),
            spv::OPDPDY | spv::OPDPDYCOARSE => (false, false, true),
            spv::OPFWIDTH | spv::OPFWIDTHCOARSE => (false, true, true),
            spv::OPDPDXFINE => (true, true, false),
            spv::OPDPDYFINE => (true, false, true),
            _ => (true, true, true),
        };
        let perms = |along_x: bool| match (fine, along_x) {
            (false, true) => (0x00, 0x55),
            (false, false) => (0x00, 0xaa),
            (true, true) => (0xa0, 0xf5),
            (true, false) => (0x44, 0xee),
        };
        let src = self
            .get_val(blk, need_op(&inst.operands, 0, "a derivative")?)?
            .as_components()?;
        let mut out = Vec::with_capacity(src.len());
        for v in src {
            let v = self.ensure_vgpr(blk, v);
            let mut axis = |along_x| {
                let (sub, spread) = perms(along_x);
                self.func.emit(
                    blk,
                    ValInfo::V1,
                    Op::Derivative {
                        src: v,
                        sub,
                        spread,
                    },
                )
            };
            out.push(match (x, y) {
                (true, true) => {
                    let (dx, dy) = (axis(true), axis(false));
                    let dx = self.un(blk, ValInfo::V1, UnOp::AbsF, dx);
                    let dy = self.un(blk, ValInfo::V1, UnOp::AbsF, dy);
                    self.bin(blk, ValInfo::V1, BinOp::AddF, dx, dy)
                }
                _ => axis(x),
            });
        }
        self.set_val(res, LoweredVal::from_components(out));
        Ok(())
    }

    pub(super) fn lower_idot(
        &mut self,
        blk: BlockId,
        op: u16,
        ops: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        const V: ValInfo = ValInfo::V1;
        let (a_signed, b_signed, sat) = match op {
            spv::OPSDOT => (true, true, false),
            spv::OPUDOT => (false, false, false),
            spv::OPSUDOT => (true, false, false),
            spv::OPSDOTACCSAT => (true, true, true),
            spv::OPUDOTACCSAT => (false, false, true),
            _ => (true, false, true),
        };
        let v1 = self.get_val(blk, ops[0])?.as_components()?;
        let v2 = self.get_val(blk, ops[1])?.as_components()?;
        if v1.len() != v2.len() || v1.is_empty() {
            return Err(CompileError::new("mismatched integer dot product operands"));
        }
        let res_signed = a_signed || b_signed;
        let zero = self.emit_const_s(blk, 0);
        let one = self.emit_const_s(blk, 1);

        if v1.len() == 1 {
            // Packed 4x8-bit in a single 32-bit word: sum of 4 products never overflows i32/u32.
            let (p1, p2) = (self.ensure_vgpr(blk, v1[0]), self.ensure_vgpr(blk, v2[0]));
            let mut dot = zero;
            for k in 0..4u8 {
                let off = k * 8;
                let bfe = |s: bool, src| {
                    if s {
                        Op::BfeI32 {
                            src,
                            offset: off,
                            width: 8,
                        }
                    } else {
                        Op::BfeU32 {
                            src,
                            offset: off,
                            width: 8,
                        }
                    }
                };
                let a = self.func.emit(blk, V, bfe(a_signed, p1));
                let b = self.func.emit(blk, V, bfe(b_signed, p2));
                let prod = self.bin(blk, V, BinOp::Mul, a, b);
                dot = if k == 0 {
                    prod
                } else {
                    self.bin(blk, V, BinOp::Add, dot, prod)
                };
            }
            if !sat {
                return Ok(LoweredVal::Scalar(dot));
            }
            let acc = self.get_val(blk, ops[2])?.as_scalar()?;
            let acc = self.ensure_vgpr(blk, acc);
            return Ok(LoweredVal::Scalar(
                self.sat_add_32(blk, acc, dot, res_signed),
            ));
        }

        if !sat {
            let mut sum = zero;
            for (k, (&a, &b)) in v1.iter().zip(&v2).enumerate() {
                let prod = self.bin(blk, V, BinOp::Mul, a, b);
                sum = if k == 0 {
                    prod
                } else {
                    self.bin(blk, V, BinOp::Add, sum, prod)
                };
            }
            return Ok(LoweredVal::Scalar(sum));
        }

        let acc = self.get_val(blk, ops[2])?.as_scalar()?;
        let acc = self.ensure_vgpr(blk, acc);
        let mut lo = acc;
        let mut hi = if res_signed {
            let sh = self.emit_const_s(blk, 31);
            self.bin(blk, V, BinOp::Ashr, acc, sh)
        } else {
            self.ensure_vgpr(blk, zero)
        };
        for (&a, &b) in v1.iter().zip(&v2) {
            let plo = self.bin(blk, V, BinOp::Mul, a, b);
            let phi = match (a_signed, b_signed) {
                (true, true) => self.bin(blk, V, BinOp::MulHiI, a, b),
                (false, false) => self.bin(blk, V, BinOp::MulHiU, a, b),
                (true, false) => {
                    let uhi = self.bin(blk, V, BinOp::MulHiU, a, b);
                    let neg = self
                        .func
                        .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, a, zero));
                    let corr = self.select(blk, V, neg, b, zero);
                    self.bin(blk, V, BinOp::Sub, uhi, corr)
                }
                (false, true) => {
                    let uhi = self.bin(blk, V, BinOp::MulHiU, a, b);
                    let neg = self
                        .func
                        .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, b, zero));
                    let corr = self.select(blk, V, neg, a, zero);
                    self.bin(blk, V, BinOp::Sub, uhi, corr)
                }
            };
            let new_lo = self.bin(blk, V, BinOp::Add, lo, plo);
            let carry_c = self
                .func
                .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtU32, new_lo, lo));
            let carry = self.select(blk, V, carry_c, one, zero);
            let hi1 = self.bin(blk, V, BinOp::Add, hi, phi);
            lo = new_lo;
            hi = self.bin(blk, V, BinOp::Add, hi1, carry);
        }
        if !res_signed {
            let ovf = self
                .func
                .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::NeU32, hi, zero));
            let max_u = self.emit_const_s(blk, u32::MAX);
            return Ok(LoweredVal::Scalar(self.select(blk, V, ovf, max_u, lo)));
        }
        let neg_one = self.emit_const_s(blk, u32::MAX);
        let imax = self.emit_const_s(blk, i32::MAX as u32);
        let imin = self.emit_const_s(blk, i32::MIN as u32);
        let hi_gt0 = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::GtI32, hi, zero));
        let hi_eq0 = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::EqU32, hi, zero));
        let lo_neg = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, lo, zero));
        let hi_eq0_lo_neg = self.bin(blk, ValInfo::S1, BinOp::And, hi_eq0, lo_neg);
        let pos_ovf = self.bin(blk, ValInfo::S1, BinOp::Or, hi_gt0, hi_eq0_lo_neg);

        let hi_ltm1 = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, hi, neg_one));
        let hi_eqm1 = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::EqU32, hi, neg_one));
        let lo_pos = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::GeI32, lo, zero));
        let hi_eqm1_lo_pos = self.bin(blk, ValInfo::S1, BinOp::And, hi_eqm1, lo_pos);
        let neg_ovf = self.bin(blk, ValInfo::S1, BinOp::Or, hi_ltm1, hi_eqm1_lo_pos);

        let clamped = self.select(blk, V, neg_ovf, imin, lo);
        Ok(LoweredVal::Scalar(
            self.select(blk, V, pos_ovf, imax, clamped),
        ))
    }

    fn sat_add_32(&mut self, blk: BlockId, acc: Val, dot: Val, signed: bool) -> Val {
        const V: ValInfo = ValInfo::V1;
        let sum = self.bin(blk, V, BinOp::Add, acc, dot);
        if !signed {
            let ovf = self
                .func
                .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtU32, sum, acc));
            let max_u = self.emit_const_s(blk, u32::MAX);
            return self.select(blk, V, ovf, max_u, sum);
        }
        let zero = self.emit_const_s(blk, 0);
        let xa = self.bin(blk, V, BinOp::Xor, acc, sum);
        let xd = self.bin(blk, V, BinOp::Xor, dot, sum);
        let both = self.bin(blk, V, BinOp::And, xa, xd);
        let ovf = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, both, zero));
        let neg = self
            .func
            .emit(blk, ValInfo::VCC, Op::Cmp(CmpOp::LtI32, dot, zero));
        let imax = self.emit_const_s(blk, i32::MAX as u32);
        let imin = self.emit_const_s(blk, i32::MIN as u32);
        let clamped = self.select(blk, V, neg, imin, imax);
        self.select(blk, V, ovf, clamped, sum)
    }

    fn int_bits(&self, ty: u32) -> Option<u32> {
        match self.spv.ty(ty) {
            Some(&SpvType::Int { bits, .. }) => Some(bits),
            Some(&SpvType::Vector { elem, .. }) => match self.spv.ty(elem) {
                Some(&SpvType::Int { bits, .. }) => Some(bits),
                _ => None,
            },
            _ => None,
        }
    }

    fn is_int64_id(&self, id: u32) -> bool {
        self.ty_of(id)
            .ok()
            .and_then(|t| self.int_bits(t))
            .is_some_and(|b| b == 64)
    }

    pub(super) fn float_bits(&self, ty: u32) -> Option<u32> {
        let ty = match self.spv.ty(ty) {
            Some(&SpvType::Vector { elem, .. }) => elem,
            _ => ty,
        };
        match self.spv.ty(ty) {
            Some(&SpvType::Float { bits }) => Some(bits),
            _ => None,
        }
    }

    pub(super) fn lower_float_convert(
        &mut self,
        blk: BlockId,
        res: u32,
        src_id: u32,
        dst_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        let src_bits = self.float_bits(self.ty_of(src_id)?);
        let comps = self.get_val(blk, src_id)?.as_components()?;
        let cvt = match (src_bits, self.float_bits(dst_ty)) {
            (Some(a), Some(b)) if a == b => return Ok(LoweredVal::from_components(comps)),
            (Some(16), Some(32)) => UnOp::CvtF32F16,
            (Some(32), Some(16)) => UnOp::CvtF16F32,
            (a, b) => {
                return Err(CompileError::new(format!(
                    "unsupported float width conversion {a:?} -> {b:?}"
                )));
            }
        };
        let rounding = self.spv.decoration(res).and_then(|d| d.fp_rounding);
        let toward_zero = match rounding {
            None | Some(spv::FP_ROUNDING_RTE) => false,
            Some(spv::FP_ROUNDING_RTZ) if cvt == UnOp::CvtF16F32 => true,
            Some(mode) => {
                return Err(CompileError::new(format!(
                    "a float conversion rounding by mode {mode}"
                )));
            }
        };
        let mut out = Vec::with_capacity(comps.len());
        for x in comps {
            let near = self.un(blk, ValInfo::V1, cvt, x);
            out.push(match toward_zero {
                true => self.half_toward_zero(blk, x, near),
                false => near,
            });
        }
        Ok(LoweredVal::from_components(out))
    }

    /// `near`, the half nearest `x`, as the half next toward zero where
    /// it lies past `x`. The card converts to the nearest only. A half's
    /// bits less one is the half next toward zero, the largest finite one
    /// from an infinity; a NaN lies past nothing.
    fn half_toward_zero(&mut self, blk: BlockId, x: Val, near: Val) -> Val {
        let back = self.un(blk, ValInfo::V1, UnOp::CvtF32F16, near);
        let size = self.emit_const_s(blk, 0x7fff_ffff);
        let [reached, asked] = [back, x].map(|v| {
            let v = self.ensure_vgpr(blk, v);
            self.bin(blk, ValInfo::V1, BinOp::And, v, size)
        });
        let past = Op::Cmp(CmpOp::GtF32, reached, asked);
        let past = self.func.emit(blk, ValInfo::VCC, past);
        let one = self.emit_const_s(blk, 1);
        let inward = self.bin(blk, ValInfo::V1, BinOp::Sub, near, one);
        self.select(blk, ValInfo::V1, past, inward, near)
    }

    pub(super) fn extend(&mut self, blk: BlockId, x: Val, bits: u32, signed: bool) -> Val {
        if let Some(&c) = self.consts.get(&x) {
            let up = 32 - bits;
            let c = if signed {
                ((c << up) as i32 >> up) as u32
            } else {
                c << up >> up
            };
            return self.emit_const_s(blk, c);
        }
        let (src, offset, width) = (x, 0, bits as u8);
        let op = if signed {
            Op::BfeI32 { src, offset, width }
        } else {
            Op::BfeU32 { src, offset, width }
        };
        self.func.emit(blk, self.like(&[x]), op)
    }

    pub(super) fn like(&self, of: &[Val]) -> ValInfo {
        if of.iter().any(|&v| self.func.info(v).bank == Bank::Vgpr) {
            ValInfo::V1
        } else {
            ValInfo::S1
        }
    }

    pub(super) fn lower_bitcast(
        &mut self,
        blk: BlockId,
        src_id: u32,
        dst_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        let comps = self.get_val(blk, src_id)?.as_components()?;
        let sb = self.component_bits(self.ty_of(src_id)?);
        let db = self.component_bits(dst_ty);
        let mut out = Vec::new();
        if sb < db {
            for group in comps.chunks((db / sb) as usize) {
                let mut acc = None;
                for (j, &c) in (0u32..).zip(group) {
                    let at = j * sb;
                    // Above the top of a dword its high bits fall away;
                    // below, they would land on the next component's.
                    let mut part = if at + sb < db {
                        self.extend(blk, c, sb, false)
                    } else {
                        c
                    };
                    if at > 0 {
                        let by = self.emit_const_s(blk, at);
                        part = self.bin(blk, self.like(&[part]), BinOp::Shl, part, by);
                    }
                    acc = Some(match acc {
                        Some(a) => self.bin(blk, self.like(&[a, part]), BinOp::Or, a, part),
                        None => part,
                    });
                }
                out.extend(acc);
            }
        } else {
            for c in comps {
                out.push(c);
                for j in 1..sb / db {
                    let (src, offset, width) = (c, (j * db) as u8, db as u8);
                    out.push(self.func.emit(
                        blk,
                        self.like(&[c]),
                        Op::BfeU32 { src, offset, width },
                    ));
                }
            }
        }
        Ok(LoweredVal::from_components(out))
    }

    pub(super) fn lower_int_convert(
        &mut self,
        blk: BlockId,
        signed: bool,
        src_id: u32,
        dst_ty: u32,
    ) -> Result<LoweredVal, CompileError> {
        let src_bits = self.int_bits(self.ty_of(src_id)?).unwrap_or(32);
        let dst_bits = self.int_bits(dst_ty).unwrap_or(32);
        let mut comps = self.get_val(blk, src_id)?.as_components()?;
        if src_bits < 32 && dst_bits > src_bits {
            for x in &mut comps {
                *x = self.extend(blk, *x, src_bits, signed);
            }
        }
        let held = |bits: u32| bits.max(32);
        match (held(src_bits), held(dst_bits)) {
            (32, 32) | (64, 64) => Ok(LoweredVal::from_components(comps)),
            (32, 64) => {
                let mut out = Vec::with_capacity(comps.len() * 2);
                let c31 = self.emit_const_s(blk, 31);
                let zero = self.emit_const_s(blk, 0);
                for x in comps {
                    let hi = if signed {
                        let info = if self.func.info(x).bank == Bank::Vgpr {
                            ValInfo::V1
                        } else {
                            ValInfo::S1
                        };
                        self.bin(blk, info, BinOp::Ashr, x, c31)
                    } else {
                        zero
                    };
                    out.push(x);
                    out.push(hi);
                }
                Ok(LoweredVal::from_components(out))
            }
            (64, 32) => {
                let out: Vec<Val> = comps.into_iter().step_by(2).collect();
                Ok(LoweredVal::from_components(out))
            }
            _ => Err(CompileError::new(format!(
                "unsupported integer width conversion {src_bits} -> {dst_bits}"
            ))),
        }
    }

    pub(super) fn lower_alu64_pair(
        &mut self,
        blk: BlockId,
        op: u16,
        operands: &[u32],
    ) -> Result<LoweredVal, CompileError> {
        let a = self.get_val(blk, operands[0])?.as_components()?;
        let b = self.get_val(blk, operands[1])?.as_components()?;
        if a.len() < 2 || b.len() < 2 || a.len() % 2 != 0 || b.len() % 2 != 0 {
            return Err(CompileError::new("64-bit ALU operand width mismatch"));
        }
        let n = (a.len() / 2).max(b.len() / 2);
        let mut out = Vec::new();
        for i in 0..n {
            let ai = (i * 2).min(a.len() - 2);
            let bi = (i * 2).min(b.len() - 2);
            let ap = [a[ai], a[ai + 1]];
            let bp = [b[bi], b[bi + 1]];
            match op {
                spv::OPIADD => out.extend(self.add_u64_pair(blk, ap, bp)),
                spv::OPISUB => out.extend(self.sub_u64_pair(blk, ap, bp)),
                spv::OPIMUL => out.extend(self.mul_u64_pair(blk, ap, bp)),
                spv::OPBITWISEAND | spv::OPBITWISEOR | spv::OPBITWISEXOR => {
                    out.push(self.lower_bin_elem(blk, op, ap[0], bp[0])?);
                    out.push(self.lower_bin_elem(blk, op, ap[1], bp[1])?);
                }
                spv::OPIEQUAL | spv::OPINOTEQUAL => {
                    let lo_c = self.lower_bin_elem(blk, op, ap[0], bp[0])?;
                    let hi_c = self.lower_bin_elem(blk, op, ap[1], bp[1])?;
                    let join = if op == spv::OPIEQUAL {
                        spv::OPLOGICALAND
                    } else {
                        spv::OPLOGICALOR
                    };
                    out.push(self.lower_bin_elem(blk, join, lo_c, hi_c)?);
                }
                spv::OPULESSTHAN
                | spv::OPULESSTHANEQUAL
                | spv::OPUGREATERTHAN
                | spv::OPUGREATERTHANEQUAL => {
                    let hi_strict = match op {
                        spv::OPULESSTHAN | spv::OPULESSTHANEQUAL => spv::OPULESSTHAN,
                        _ => spv::OPUGREATERTHAN,
                    };
                    let hi_lt = self.lower_bin_elem(blk, hi_strict, ap[1], bp[1])?;
                    let hi_eq = self.lower_bin_elem(blk, spv::OPIEQUAL, ap[1], bp[1])?;
                    let lo_cmp = self.lower_bin_elem(blk, op, ap[0], bp[0])?;
                    let eq_and_lo = self.lower_bin_elem(blk, spv::OPLOGICALAND, hi_eq, lo_cmp)?;
                    out.push(self.lower_bin_elem(blk, spv::OPLOGICALOR, hi_lt, eq_and_lo)?);
                }
                _ => {
                    return Err(CompileError::new(format!(
                        "unsupported 64-bit spir-v op {op}"
                    )));
                }
            }
        }
        Ok(LoweredVal::from_components(out))
    }

    fn sub_u64_pair(&mut self, blk: BlockId, a: [Val; 2], b: [Val; 2]) -> [Val; 2] {
        let div = self.is_divergent_bin(a[0], b[0]) || self.is_divergent_bin(a[1], b[1]);
        let info = if div { ValInfo::V1 } else { ValInfo::S1 };
        let lo = self.bin(blk, info, BinOp::Sub, a[0], b[0]);
        let cmp_info = if div { ValInfo::VCC } else { ValInfo::SCC };
        let borrow_b = self
            .func
            .emit(blk, cmp_info, Op::Cmp(CmpOp::LtU32, a[0], b[0]));
        let one = self.emit_const_s(blk, 1);
        let zero = self.emit_const_s(blk, 0);
        let borrow = if div {
            let vz = self.ensure_vgpr(blk, zero);
            self.select(blk, ValInfo::V1, borrow_b, one, vz)
        } else {
            self.select(blk, ValInfo::S1, borrow_b, one, zero)
        };
        let hi0 = self.bin(blk, info, BinOp::Sub, a[1], b[1]);
        let hi = self.bin(blk, info, BinOp::Sub, hi0, borrow);
        [lo, hi]
    }

    fn mul_u64_pair(&mut self, blk: BlockId, a: [Val; 2], b: [Val; 2]) -> [Val; 2] {
        let div = self.is_divergent_bin(a[0], b[0]) || self.is_divergent_bin(a[1], b[1]);
        let info = if div { ValInfo::V1 } else { ValInfo::S1 };
        let lo = self.bin(blk, info, BinOp::Mul, a[0], b[0]);
        let hi0 = self.bin(blk, info, BinOp::MulHiU, a[0], b[0]);
        let hi1 = self.bin(blk, info, BinOp::Mul, a[0], b[1]);
        let hi2 = self.bin(blk, info, BinOp::Mul, a[1], b[0]);
        let hi_a = self.bin(blk, info, BinOp::Add, hi0, hi1);
        let hi = self.bin(blk, info, BinOp::Add, hi_a, hi2);
        [lo, hi]
    }
}
