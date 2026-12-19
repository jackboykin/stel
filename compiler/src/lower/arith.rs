use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, need_op, need_result, unsupported};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;
use crate::spirv_operands::{OpShape, op_shape};

fn at(of: &[Val], i: usize) -> Result<Val, CompileError> {
    (of.get(i).or(of.last()).copied()).ok_or_else(|| CompileError::new("an operand of no dwords"))
}

impl LowerCtx<'_> {
    pub(super) fn un(&mut self, blk: BlockId, info: ValInfo, op: UnOp, a: Val) -> Val {
        if self.is_double(a) {
            return self.double_un(blk, op, a);
        }
        self.func.emit(blk, info, Op::Un(op, a))
    }

    pub(super) fn bin(&mut self, blk: BlockId, info: ValInfo, op: BinOp, a: Val, b: Val) -> Val {
        let info = match self.is_double(a) || self.is_double(b) {
            true => ValInfo::V2,
            false => info,
        };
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
        if self.is_double(if_true) {
            let (t, f) = (self.dwords(blk, if_true), self.dwords(blk, if_false));
            let [low, high] = [0, 1].map(|k| self.select(blk, ValInfo::V1, cond, t[k], f[k]));
            return self.double(blk, low, high);
        }
        // A truth value held as a condition is no operand: it becomes 1 or 0.
        let [if_true, if_false] = [if_true, if_false].map(|v| match self.func.info(v).bank {
            Bank::Scc | Bank::Vcc => self.ensure_vgpr(blk, v),
            _ => v,
        });
        let op = Op::Select {
            cond,
            if_true,
            if_false,
        };
        self.func.emit(blk, info, op)
    }

    fn opposite(&mut self, blk: BlockId, x: Val) -> Val {
        let (x, info) = match self.func.info(x).bank {
            Bank::Vcc => return self.un(blk, self.func.vcc(), UnOp::Not, x),
            Bank::Vgpr => (x, self.func.vcc()),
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
            spv::OPFORDEQUAL => Some(CmpOp::EqF),
            spv::OPFORDNOTEQUAL => Some(CmpOp::NeF),
            spv::OPFORDLESSTHAN => Some(CmpOp::LtF),
            spv::OPFORDLESSTHANEQUAL => Some(CmpOp::LeF),
            spv::OPFORDGREATERTHAN => Some(CmpOp::GtF),
            spv::OPFORDGREATERTHANEQUAL => Some(CmpOp::GeF),
            spv::OPFUNORDEQUAL => Some(CmpOp::UnordEqF),
            spv::OPFUNORDNOTEQUAL => Some(CmpOp::UnordNeF),
            spv::OPFUNORDLESSTHAN => Some(CmpOp::UnordLtF),
            spv::OPFUNORDLESSTHANEQUAL => Some(CmpOp::UnordLeF),
            spv::OPFUNORDGREATERTHAN => Some(CmpOp::UnordGtF),
            spv::OPFUNORDGREATERTHANEQUAL => Some(CmpOp::UnordGeF),
            _ => None,
        };
        let res = match op {
            spv::OPFDIV => self.quotient(blk, a, b),
            // a - b * floor(a / b), as SPIR-V defines it: the remainder
            // takes the sign of b.
            spv::OPFREM | spv::OPFMOD => {
                let q = self.quotient(blk, a, b);
                let cut = match op {
                    spv::OPFREM => UnOp::Trunc,
                    _ => UnOp::Floor,
                };
                let whole = self.un(blk, V, cut, q);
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
                    self.bin(blk, self.func.vcc(), bop, va, vb)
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
            spv::OPUDIV | spv::OPUMOD if self.consts.get(&b).is_some_and(|&d| d != 0) => {
                let d = self.consts[&b];
                let q = self.divided_by(blk, int, a, d);
                if op == spv::OPUDIV {
                    return Ok(q);
                }
                let qd = self.bin(blk, int, BinOp::Mul, q, b);
                self.bin(blk, int, BinOp::Sub, a, qd)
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
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::GeU32, rem0, b));
                let q1_inc = self.bin(blk, V, BinOp::Add, q0, one);
                let q1 = self.select(blk, V, ge1, q1_inc, q0);
                let rem1_dec = self.bin(blk, V, BinOp::Sub, rem0, b);
                let rem1 = self.select(blk, V, ge1, rem1_dec, rem0);

                let ge2 = self
                    .func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::GeU32, rem1, b));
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
                let some = self.func.emit(blk, self.func.vcc(), cmp(CmpOp::NeU32, rem));
                let differ = self
                    .func
                    .emit(blk, self.func.vcc(), cmp(CmpOp::LtI32, signs));
                let moves = self.bin(blk, self.func.vcc(), BinOp::And, some, differ);
                let moved = self.bin(blk, V, BinOp::Add, rem, b);
                self.select(blk, V, moves, moved, rem)
            }
            _ => match (int_cmp, float_cmp) {
                (Some(c), _) if !div => self.func.emit(blk, ValInfo::SCC, Op::Cmp(c, a, b)),
                (Some(c), _) | (None, Some(c)) => {
                    self.func.emit(blk, self.func.vcc(), Op::Cmp(c, a, b))
                }
                (None, None) => return Err(unsupported(op)),
            },
        };
        Ok(res)
    }

    fn divided_by(&mut self, blk: BlockId, info: ValInfo, a: Val, d: u32) -> Val {
        let mut k = |c: u32| self.emit_const_s(blk, c);
        match DivPlan::of(d) {
            DivPlan::Shift(s) => {
                let s = k(s);
                self.bin(blk, info, BinOp::Lshr, a, s)
            }
            DivPlan::High { m, s } => {
                let (m, s) = (k(m), k(s));
                let t = self.bin(blk, info, BinOp::MulHiU, a, m);
                self.bin(blk, info, BinOp::Lshr, t, s)
            }
            DivPlan::HighAdd { m, s } => {
                let m = k(m);
                let one = k(1);
                let s = k(s - 1);
                let t = self.bin(blk, info, BinOp::MulHiU, a, m);
                let rest = self.bin(blk, info, BinOp::Sub, a, t);
                let half = self.bin(blk, info, BinOp::Lshr, rest, one);
                let sum = self.bin(blk, info, BinOp::Add, half, t);
                self.bin(blk, info, BinOp::Lshr, sum, s)
            }
        }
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
                        Op::Cmp(CmpOp::UnordNeF, x, x)
                    } else {
                        let size = self.un(blk, V, UnOp::AbsF, x);
                        let infinity = self.float_like(blk, x, f64::INFINITY);
                        Op::Cmp(CmpOp::EqF, size, infinity)
                    };
                    out.push(self.func.emit(blk, self.func.vcc(), cmp));
                }
                Ok(LoweredVal::from_components(out))
            }
            spv::OPSNEGATE
            | spv::OPFNEGATE
            | spv::OPNOT
            | spv::OPBITCOUNT
            | spv::OPBITREVERSE
            | spv::OPLOGICALNOT => {
                let x_id = need_op(operands, 0, "unary ALU")?;
                let xs = self.get_val(blk, x_id)?.as_components()?;
                let narrow = 32 - self.int_bits(self.ty_of(x_id)?).unwrap_or(32);
                let mut out = Vec::with_capacity(xs.len());
                for x in xs {
                    let bank = self.func.info(x).bank;
                    let int = if bank == Bank::Vgpr { V } else { ValInfo::S1 };
                    out.push(match op {
                        spv::OPSNEGATE => self.un(blk, int, UnOp::Neg, x),
                        spv::OPNOT => self.un(blk, int, UnOp::Not, x),
                        spv::OPBITCOUNT => self.un(blk, int, UnOp::BitCount, x),
                        spv::OPBITREVERSE => {
                            let r = self.un(blk, int, UnOp::BitReverse, x);
                            match narrow {
                                0 => r,
                                _ => {
                                    let by = self.emit_const_s(blk, narrow);
                                    self.bin(blk, int, BinOp::Lshr, r, by)
                                }
                            }
                        }
                        spv::OPFNEGATE => self.un(blk, V, UnOp::NegF, x),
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
                for (i, (&t, &f)) in ts.iter().zip(&fs).enumerate() {
                    let c = conds[i * conds.len() / ts.len()];
                    out.push(self.choose(blk, c, t, f)?);
                }
                Ok(LoweredVal::from_components(out))
            }
            spv::OPBITFIELDUEXTRACT | spv::OPBITFIELDSEXTRACT | spv::OPBITFIELDINSERT => {
                let insert = op == spv::OPBITFIELDINSERT;
                let unsigned = op == spv::OPBITFIELDUEXTRACT;
                let k = usize::from(insert);
                let base = self.get_val(blk, need_op(operands, 0, "a bit field")?)?;
                let off_id = need_op(operands, k + 1, "a bit field")?;
                let cnt_id = need_op(operands, k + 2, "a bit field")?;
                let (offset, width) = (self.known(off_id), self.known(cnt_id));
                // The card extracts a field of 0..=31 bits at a constant
                // offset. A field of all 32 starts at 0 and is the value.
                if !insert && let (Ok(src), Some(width)) = (base.as_scalar(), width) {
                    let off = self.low_dword(blk, off_id)?;
                    let (src, offset) = match offset {
                        Some(o) => (src, o as u8),
                        None => (
                            self.lower_bin_elem(blk, spv::OPSHIFTRIGHTLOGICAL, src, off)?,
                            0,
                        ),
                    };
                    if width >= 32 {
                        return Ok(LoweredVal::Scalar(src));
                    }
                    let width = width as u8;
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
                    return Ok(LoweredVal::Scalar(self.func.emit(blk, info, bfe)));
                }
                // Any other field goes by its mask: `count` ones, which a
                // shift by `count` alone cannot make of 32, since a shift
                // takes its amount modulo 32.
                let off = self.low_dword(blk, off_id)?;
                let count = self.low_dword(blk, cnt_id)?;
                let bin = |ctx: &mut Self, op, a, b| ctx.lower_bin_elem(blk, op, a, b);
                let one = self.emit_const_s(blk, 1);
                let five = self.emit_const_s(blk, 5);
                let all = self.emit_const_s(blk, 32);
                let whole = bin(self, spv::OPSHIFTRIGHTLOGICAL, count, five)?;
                let whole = bin(self, spv::OPIADD, whole, one)?;
                let ones = bin(self, spv::OPSHIFTLEFTLOGICAL, one, count)?;
                let ones = bin(self, spv::OPISUB, ones, whole)?;
                let field = if insert {
                    self.get_val(blk, need_op(operands, 1, "a bit field")?)?
                } else {
                    base.clone()
                };
                let mut out = Vec::new();
                for (x, field) in base
                    .as_components()?
                    .into_iter()
                    .zip(field.as_components()?)
                {
                    out.push(if insert {
                        let at = bin(self, spv::OPSHIFTLEFTLOGICAL, ones, off)?;
                        let put = bin(self, spv::OPSHIFTLEFTLOGICAL, field, off)?;
                        let differ = bin(self, spv::OPBITWISEXOR, x, put)?;
                        let differ = bin(self, spv::OPBITWISEAND, differ, at)?;
                        bin(self, spv::OPBITWISEXOR, x, differ)?
                    } else {
                        let down = bin(self, spv::OPSHIFTRIGHTLOGICAL, x, off)?;
                        let got = bin(self, spv::OPBITWISEAND, down, ones)?;
                        if unsigned {
                            got
                        } else {
                            let up = bin(self, spv::OPISUB, all, count)?;
                            let top = bin(self, spv::OPSHIFTLEFTLOGICAL, got, up)?;
                            bin(self, spv::OPSHIFTRIGHTARITHMETIC, top, up)?
                        }
                    });
                }
                Ok(LoweredVal::from_components(out))
            }
            _ => {
                let binary = |s: OpShape| s.needs == 4 && s.prefix_len == 2 && s.prefix_ids == 0b11;
                if !op_shape(op).is_some_and(binary) {
                    return Err(unsupported(op));
                }
                let a = self.get_val(blk, operands[0])?.as_components()?;
                let b = self.get_val(blk, operands[1])?.as_components()?;
                let n = a.len().max(b.len());
                let mut out = Vec::with_capacity(n);
                for i in 0..n {
                    let av = at(&a, i)?;
                    let bv = at(&b, i)?;
                    out.push(self.lower_bin_elem(blk, op, av, bv)?);
                }
                Ok(LoweredVal::from_components(out))
            }
        }
    }

    /// A bit field's offset or count, which may be an integer of any width
    /// and means no more than its low dword holds.
    fn low_dword(&mut self, blk: BlockId, id: u32) -> Result<Val, CompileError> {
        let dwords = self.get_val(blk, id)?.as_components()?;
        (dwords.first().copied()).ok_or_else(|| CompileError::new("a bit field of no extent"))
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
            for (i, &x) in a.iter().enumerate() {
                let y = at(&b, i)?;
                let per_lane = float || self.is_divergent_bin(x, y);
                let info = if per_lane { V } else { ValInfo::S1 };
                out.push(self.bin(blk, info, bop, x, y));
            }
        } else if let Some((max, min)) = clamp {
            let lo = self.get_val(blk, args[1])?.as_components()?;
            let hi = self.get_val(blk, args[2])?.as_components()?;
            for (i, &x) in a.iter().enumerate() {
                let l = at(&lo, i)?;
                let h = at(&hi, i)?;
                let t = self.bin(blk, V, max, x, l);
                out.push(self.bin(blk, V, min, t, h));
            }
        } else if ext_op == spv::GLSL_STD_450_FMA {
            let b = self.get_val(blk, args[1])?.as_components()?;
            let c = self.get_val(blk, args[2])?.as_components()?;
            for (i, &x) in a.iter().enumerate() {
                out.push(self.fma(blk, x, at(&b, i)?, at(&c, i)?));
            }
        } else if ext_op == spv::GLSL_STD_450_FMIX {
            let y = self.get_val(blk, args[1])?.as_components()?;
            let t = self.get_val(blk, args[2])?.as_components()?;
            for (i, &x) in a.iter().enumerate() {
                let y = at(&y, i)?;
                let t = at(&t, i)?;
                let d = self.bin(blk, V, BinOp::SubF, y, x);
                out.push(self.fma(blk, d, t, x));
            }
        } else if ext_op == spv::GLSL_STD_450_POW {
            // exp2(y * log2(x)): GLSL leaves x < 0, and x = 0 with y <= 0, undefined.
            let y = self.get_val(blk, args[1])?.as_components()?;
            for (i, &x) in a.iter().enumerate() {
                let l = self.un(blk, V, UnOp::Log2, x);
                let p = self.bin(blk, V, BinOp::MulF, at(&y, i)?, l);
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
            for &x in &a {
                let [zero, one, minus_one] = [0.0, 1.0, -1.0].map(|k| self.float_like(blk, x, k));
                let above = self
                    .func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::GtF, x, zero));
                let below = self
                    .func
                    .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::LtF, x, zero));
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
        struct DerivKind {
            fine: bool,
            x: bool,
            y: bool,
        }
        // ACO's quad permutes: the lane subtracted, then the lane spread. A
        // plain derivative is the coarse one.
        let DerivKind { fine, x, y } = match inst.opcode {
            spv::OPDPDX | spv::OPDPDXCOARSE => DerivKind {
                fine: false,
                x: true,
                y: false,
            },
            spv::OPDPDY | spv::OPDPDYCOARSE => DerivKind {
                fine: false,
                x: false,
                y: true,
            },
            spv::OPFWIDTH | spv::OPFWIDTHCOARSE => DerivKind {
                fine: false,
                x: true,
                y: true,
            },
            spv::OPDPDXFINE => DerivKind {
                fine: true,
                x: true,
                y: false,
            },
            spv::OPDPDYFINE => DerivKind {
                fine: true,
                x: false,
                y: true,
            },
            _ => DerivKind {
                fine: true,
                x: true,
                y: true,
            },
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
        struct DotKind {
            a_signed: bool,
            b_signed: bool,
            sat: bool,
        }
        let DotKind {
            a_signed,
            b_signed,
            sat,
        } = match op {
            spv::OPSDOT => DotKind {
                a_signed: true,
                b_signed: true,
                sat: false,
            },
            spv::OPUDOT => DotKind {
                a_signed: false,
                b_signed: false,
                sat: false,
            },
            spv::OPSUDOT => DotKind {
                a_signed: true,
                b_signed: false,
                sat: false,
            },
            spv::OPSDOTACCSAT => DotKind {
                a_signed: true,
                b_signed: true,
                sat: true,
            },
            spv::OPUDOTACCSAT => DotKind {
                a_signed: false,
                b_signed: false,
                sat: true,
            },
            _ => DotKind {
                a_signed: true,
                b_signed: false,
                sat: true,
            },
        };
        let dot = match self.packed_pair(blk, ops)? {
            Some([a, b]) => {
                let zero = self.emit_const_s(blk, 0);
                let signed = [a_signed, b_signed];
                (self.func).emit(
                    blk,
                    V,
                    Op::Dot4 {
                        a,
                        b,
                        acc: zero,
                        signed,
                    },
                )
            }
            None => self.dot_of_terms(blk, ops, [a_signed, b_signed])?,
        };
        if !sat {
            return Ok(LoweredVal::Scalar(dot));
        }
        let signed = a_signed || b_signed;
        let bits = self.component_bits(self.ty_of(ops[2])?);
        let acc = self.get_val(blk, ops[2])?.as_scalar()?;
        let acc = self.extend(blk, acc, bits, signed);
        let sum = self.bin(blk, V, BinOp::Add, acc, dot);
        let out = match (bits, signed) {
            (32, false) => {
                let wraps = Op::Cmp(CmpOp::LtU32, sum, acc);
                let wraps = self.func.emit(blk, self.func.vcc(), wraps);
                let most = self.emit_const_s(blk, u32::MAX);
                self.select(blk, V, wraps, most, sum)
            }
            // A sum wraps where its sign is neither term's, and then to
            // the far side of the end it passed.
            (32, true) => {
                let zero = self.emit_const_s(blk, 0);
                let xa = self.bin(blk, V, BinOp::Xor, acc, sum);
                let xd = self.bin(blk, V, BinOp::Xor, dot, sum);
                let both = self.bin(blk, V, BinOp::And, xa, xd);
                let below = |this: &mut Self, x| {
                    (this.func).emit(blk, this.func.vcc(), Op::Cmp(CmpOp::LtI32, x, zero))
                };
                let (wraps, down) = (below(self, both), below(self, dot));
                let most = self.emit_const_s(blk, i32::MAX as u32);
                let least = self.emit_const_s(blk, i32::MIN as u32);
                let end = self.select(blk, V, down, least, most);
                self.select(blk, V, wraps, end, sum)
            }
            (_, false) => {
                let most = self.emit_const_s(blk, (1 << bits) - 1);
                self.bin(blk, V, BinOp::MinU, sum, most)
            }
            (_, true) => {
                let most = self.emit_const_s(blk, (1 << (bits - 1)) - 1);
                let least = self.emit_const_s(blk, (-1i32 << (bits - 1)) as u32);
                let capped = self.bin(blk, V, BinOp::MinI, sum, most);
                self.bin(blk, V, BinOp::MaxI, capped, least)
            }
        };
        Ok(LoweredVal::Scalar(out))
    }

    fn packed_pair(&mut self, blk: BlockId, ops: &[u32]) -> Result<Option<[Val; 2]>, CompileError> {
        let packed = |this: &Self, id: u32| {
            let ty = this.ty_of(id)?;
            Ok::<_, CompileError>(!matches!(this.spv.ty(ty), Some(SpvType::Vector { .. })))
        };
        if !(packed(self, ops[0])? && packed(self, ops[1])?) {
            return Ok(None);
        }
        let a = self.get_val(blk, ops[0])?.as_scalar()?;
        let b = self.get_val(blk, ops[1])?.as_scalar()?;
        Ok(Some([a, b]))
    }

    fn dot_of_terms(
        &mut self,
        blk: BlockId,
        ops: &[u32],
        signed: [bool; 2],
    ) -> Result<Val, CompileError> {
        let v1 = self.dot_terms(blk, ops[0], signed[0])?;
        let v2 = self.dot_terms(blk, ops[1], signed[1])?;
        if v1.len() != v2.len() {
            return Err(CompileError::new("mismatched integer dot product operands"));
        }
        let mut dot = None;
        for (a, b) in v1.into_iter().zip(v2) {
            let product = self.bin(blk, ValInfo::V1, BinOp::Mul, a, b);
            dot = Some(match dot {
                Some(sum) => self.bin(blk, ValInfo::V1, BinOp::Add, sum, product),
                None => product,
            });
        }
        dot.ok_or_else(|| CompileError::new("an integer dot product of no terms"))
    }

    fn dot_terms(&mut self, blk: BlockId, id: u32, signed: bool) -> Result<Vec<Val>, CompileError> {
        let ty = self.ty_of(id)?;
        let comps = self.get_val(blk, id)?.as_components()?;
        let bits = self.component_bits(ty);
        Ok(match (self.spv.ty(ty), &comps[..]) {
            (Some(SpvType::Vector { .. }), _) => (comps.into_iter())
                .map(|c| self.extend(blk, c, bits, signed))
                .collect(),
            (_, &[packed]) => (0..4)
                .map(|k| self.field(blk, packed, 8 * k, 8, signed))
                .collect(),
            _ => return Err(CompileError::new("an integer dot product of no vectors")),
        })
    }

    pub(super) fn int_bits(&self, ty: u32) -> Option<u32> {
        let ty = match self.spv.ty(ty) {
            Some(&SpvType::Vector { elem, .. } | &SpvType::CoopMatrix { elem, .. }) => elem,
            _ => ty,
        };
        match self.spv.ty(ty) {
            Some(&SpvType::Int { bits, .. }) => Some(bits),
            _ => None,
        }
    }

    pub(super) fn is_int64_id(&self, id: u32) -> bool {
        self.ty_of(id)
            .ok()
            .and_then(|t| self.int_bits(t))
            .is_some_and(|b| b == 64)
    }

    pub(super) fn float_bits(&self, ty: u32) -> Option<u32> {
        let ty = match self.spv.ty(ty) {
            Some(&SpvType::Vector { elem, .. } | &SpvType::CoopMatrix { elem, .. }) => elem,
            _ => ty,
        };
        match self.spv.ty(ty) {
            Some(&SpvType::Float { bits, .. }) => Some(bits),
            _ => None,
        }
    }

    /// `near`, the half nearest `x`, as the half next toward zero where
    /// it lies past `x`. The card converts to the nearest only. A half's
    /// bits less one is the half next toward zero, the largest finite one
    /// from an infinity; a NaN lies past nothing.
    pub(super) fn half_toward_zero(&mut self, blk: BlockId, x: Val, near: Val) -> Val {
        let back = self.un(blk, ValInfo::V1, UnOp::CvtF32F16, near);
        let size = self.emit_const_s(blk, 0x7fff_ffff);
        let [reached, asked] = [back, x].map(|v| {
            let v = self.ensure_vgpr(blk, v);
            self.bin(blk, ValInfo::V1, BinOp::And, v, size)
        });
        let past = Op::Cmp(CmpOp::GtF, reached, asked);
        let past = self.func.emit(blk, self.func.vcc(), past);
        let one = self.emit_const_s(blk, 1);
        let inward = self.bin(blk, ValInfo::V1, BinOp::Sub, near, one);
        self.select(blk, ValInfo::V1, past, inward, near)
    }

    pub(super) fn extend(&mut self, blk: BlockId, x: Val, bits: u32, signed: bool) -> Val {
        self.field(blk, x, 0, bits, signed)
    }

    pub(super) fn field(
        &mut self,
        blk: BlockId,
        x: Val,
        offset: u32,
        bits: u32,
        signed: bool,
    ) -> Val {
        if bits == 32 {
            return x;
        }
        if let Some(&c) = self.consts.get(&x) {
            let up = 32 - bits;
            let c = c >> offset << up;
            let c = if signed {
                (c as i32 >> up) as u32
            } else {
                c >> up
            };
            return self.emit_const_s(blk, c);
        }
        let src = x;
        let offset = offset as u8;
        let width = bits as u8;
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
                    out.push(self.field(blk, c, j * db, db, false));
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
}

/// How a dword divides by a constant `d > 0` (Granlund and Montgomery,
/// "Division by invariant integers using multiplication"). With
/// `s = ceil(log2 d)` and `m = ceil(2^(32+s) / d)`, `m*d` exceeds
/// `2^(32+s)` by less than `d <= 2^s`, which is what makes
/// `a*m >> (32+s)` the quotient for every dword `a`. When `m` needs a
/// 33rd bit, its low 32 are multiplied and the `2^32 * a` added back
/// halved, so nothing overflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DivPlan {
    Shift(u32),
    High { m: u32, s: u32 },
    HighAdd { m: u32, s: u32 },
}

impl DivPlan {
    pub(crate) fn of(d: u32) -> Self {
        if d.is_power_of_two() {
            return Self::Shift(d.trailing_zeros());
        }
        let s = 32 - (d - 1).leading_zeros();
        let m = ((1u128 << (32 + s)) + u128::from(d) - 1) / u128::from(d);
        match u32::try_from(m) {
            Ok(m) => Self::High { m, s },
            Err(_) => Self::HighAdd { m: m as u32, s },
        }
    }

    #[cfg(test)]
    fn apply(self, a: u32) -> u32 {
        let hi = |m: u32| ((u64::from(a) * u64::from(m)) >> 32) as u32;
        match self {
            Self::Shift(s) => a >> s,
            Self::High { m, s } => hi(m) >> s,
            Self::HighAdd { m, s } => {
                let t = hi(m);
                (t + ((a - t) >> 1)) >> (s - 1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DivPlan;

    #[test]
    fn a_constant_divides_exactly() {
        let wide = (0..32).flat_map(|k| {
            [
                1u32 << k,
                (1u32 << k) - 1,
                (1u32 << k) + 1,
                0xffff_ffff >> k,
            ]
        });
        let divisors = (1..=1 << 16)
            .chain(wide)
            .chain((1..2000).map(|k| 0x9e37_79b9u32.wrapping_mul(k) | 1));
        for d in divisors.filter(|&d| d != 0) {
            let plan = DivPlan::of(d);
            let near = (0..64u32).flat_map(|k| {
                let q = (u32::MAX / d).wrapping_mul(k) / 64;
                let at = q.wrapping_mul(d);
                [
                    at,
                    at.wrapping_sub(1),
                    at.wrapping_add(1),
                    at.wrapping_add(d - 1),
                ]
            });
            for a in near.chain([0, 1, u32::MAX, u32::MAX - 1, u32::MAX - d + 1]) {
                assert_eq!(plan.apply(a), a / d, "{a} / {d} by {plan:?}");
            }
        }
    }
}
