use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, moves, need_op, unsupported};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::SpvInst;
use crate::spirv_defs as spv;

pub(super) type Long = [Val; 2];

impl LowerCtx<'_> {
    pub(super) fn takes_long(&self, inst: &SpvInst) -> bool {
        let mut long = inst.ty.is_some_and(|t| self.int_bits(t) == Some(64));
        inst.visit_id_operands(|id| long |= self.is_int64_id(id));
        long
    }

    pub(super) fn long(&self, inst: &SpvInst) -> bool {
        self.takes_long(inst) && !moves(inst.opcode)
    }

    /// Each scalar of `id` as two dwords. A dword's scalar is that dword twice:
    /// only its low one means anything.
    fn longs(&mut self, blk: BlockId, id: u32) -> Result<Vec<Long>, CompileError> {
        let comps = self.get_val(blk, id)?.as_components()?;
        Ok(match self.is_int64_id(id) {
            true => comps.as_chunks::<2>().0.to_vec(),
            false => comps.into_iter().map(|c| [c, c]).collect(),
        })
    }

    pub(super) fn lower_long(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        let (ext, ids) = match inst.opcode {
            spv::OPEXTINST => (
                need_op(&inst.operands, 1, "a 64-bit integer function")?,
                &inst.operands[2..],
            ),
            _ => (0, &inst.operands[..]),
        };
        let mut args = Vec::with_capacity(ids.len());
        for &id in ids {
            args.push(self.longs(blk, id)?);
        }
        let wide = ids.first().is_some_and(|&x| self.is_int64_id(x));
        let (mut out, mut high) = (Vec::<Val>::new(), Vec::<Val>::new());
        for k in 0..args.first().map_or(0, Vec::len) {
            let x: Vec<Long> = args.iter().filter_map(|a| a.get(k).copied()).collect();
            let made = match (inst.opcode, &x[..]) {
                (op, &[x, y]) if ext == 0 && !wide => {
                    [self.lower_bin_elem(blk, op, x[0], y[0])?].into()
                }
                (op, x) => self.long_op(blk, op, ext, x)?,
            };
            let (low, above) = made.split_at(made.len().min(2));
            out.extend(low);
            high.extend(above);
        }
        out.extend(high);
        Ok(LoweredVal::from_components(out))
    }

    fn long_op(
        &mut self,
        blk: BlockId,
        op: u16,
        ext: u32,
        args: &[Long],
    ) -> Result<Vec<Val>, CompileError> {
        let soft = |this: &mut Self, name, args: &[Long]| {
            let args: Vec<&[Val]> = args.iter().map(|x| &x[..]).collect();
            this.soft(blk, name, &args)
        };
        let beside = |low: Long, high: Vec<Val>| [&low[..], &high[..]].concat();
        Ok(match (op, ext, args) {
            (spv::OPSNEGATE, _, &[x]) => {
                let zero = self.emit_const_s(blk, 0);
                self.sub_u64_pair(blk, [zero; 2], x).into()
            }
            (spv::OPBITREVERSE, _, &[[low, high]]) => [high, low]
                .map(|x| self.un(blk, self.like(&[x]), UnOp::BitReverse, x))
                .into(),
            (spv::OPNOT, _, &[x]) => x
                .map(|x| self.un(blk, self.like(&[x]), UnOp::Not, x))
                .into(),
            (
                spv::OPSHIFTLEFTLOGICAL | spv::OPSHIFTRIGHTLOGICAL | spv::OPSHIFTRIGHTARITHMETIC,
                _,
                &[x, [by, _]],
            ) => self.shift64(blk, op, x, by)?.into(),
            (spv::OPBITWISEAND | spv::OPBITWISEOR | spv::OPBITWISEXOR, _, &[x, y]) => Vec::from([
                self.lower_bin_elem(blk, op, x[0], y[0])?,
                self.lower_bin_elem(blk, op, x[1], y[1])?,
            ]),
            (spv::OPIADD, _, &[x, y]) => self.add_u64_pair(blk, x, y).into(),
            (spv::OPISUB, _, &[x, y]) => self.sub_u64_pair(blk, x, y).into(),
            (spv::OPIMUL, _, &[x, y]) => self.mul_u64_pair(blk, x, y).into(),
            (spv::OPUDIV, _, x) => soft(self, "quotient(u641;u641;", x)?,
            (spv::OPUMOD, _, &[x, y]) => {
                let q = soft(self, "quotient(u641;u641;", args)?;
                let taken = self.mul_u64_pair(blk, [q[0], q[1]], y);
                self.sub_u64_pair(blk, x, taken).into()
            }
            (spv::OPSDIV, _, x) => soft(self, "quotient(i641;i641;", x)?,
            (spv::OPSREM, _, x) => soft(self, "remainder(i641;i641;", x)?,
            (spv::OPSMOD, _, x) => soft(self, "modulus(i641;i641;", x)?,
            (spv::OPIADDCARRY, _, &[x, y]) => {
                let sum = self.add_u64_pair(blk, x, y);
                beside(sum, soft(self, "less(u641;u641;", &[sum, x])?)
            }
            (spv::OPISUBBORROW, _, &[x, y]) => {
                let left = self.sub_u64_pair(blk, x, y);
                beside(left, soft(self, "less(u641;u641;", args)?)
            }
            (spv::OPUMULEXTENDED, _, &[x, y]) => {
                let low = self.mul_u64_pair(blk, x, y);
                beside(low, soft(self, "above(u641;u641;", args)?)
            }
            (spv::OPSMULEXTENDED, _, &[x, y]) => {
                let low = self.mul_u64_pair(blk, x, y);
                beside(low, soft(self, "above(i641;i641;", args)?)
            }
            (_, spv::GLSL_STD_450_SABS, x) => soft(self, "size(i641;", x)?,
            (_, spv::GLSL_STD_450_SSIGN, x) => soft(self, "signum(i641;", x)?,
            (_, spv::GLSL_STD_450_UMIN, x) => soft(self, "least(u641;u641;", x)?,
            (_, spv::GLSL_STD_450_SMIN, x) => soft(self, "least(i641;i641;", x)?,
            (_, spv::GLSL_STD_450_UMAX, x) => soft(self, "most(u641;u641;", x)?,
            (_, spv::GLSL_STD_450_SMAX, x) => soft(self, "most(i641;i641;", x)?,
            (_, spv::GLSL_STD_450_UCLAMP, x) => soft(self, "held(u641;u641;u641;", x)?,
            (_, spv::GLSL_STD_450_SCLAMP, x) => soft(self, "held(i641;i641;i641;", x)?,
            (_, spv::GLSL_STD_450_LDEXP, &[[x, _], e]) => {
                self.soft(blk, "scaled(f1;i641;", &[&[x], &e])?
            }
            (_, 0, &[x, y]) => [self.compare64(blk, op, x, y)?].into(),
            (_, 0, _) => return Err(unsupported(op)),
            _ => {
                return Err(CompileError::new(format!(
                    "unsupported GLSL.std.450 op {ext}"
                )));
            }
        })
    }

    fn flag(&mut self, blk: BlockId, info: ValInfo, cmp: CmpOp, a: Val, b: Val) -> Val {
        let per_lane = info.bank == Bank::Vgpr;
        let met = if per_lane {
            self.func.vcc()
        } else {
            ValInfo::SCC
        };
        let met = self.func.emit(blk, met, Op::Cmp(cmp, a, b));
        let one = self.emit_const_s(blk, 1);
        let mut zero = self.emit_const_s(blk, 0);
        if per_lane {
            zero = self.ensure_vgpr(blk, zero);
        }
        self.select(blk, info, met, one, zero)
    }

    fn dword(&mut self, blk: BlockId, op: BinOp, a: Val, b: Val) -> Val {
        self.bin(blk, self.like(&[a, b]), op, a, b)
    }

    pub(super) fn add_u64_pair(&mut self, blk: BlockId, a: Long, b: Long) -> Long {
        let known = |v: Val| self.consts.get(&v).copied();
        if b.map(known) == [Some(0); 2] {
            return a;
        }
        let info = self.like(&[a[0], a[1], b[0], b[1]]);
        let pair = ValInfo { width: 2, ..info };
        let sum = self.func.emit(blk, pair, Op::AddU64(a, b));
        [0, 1].map(|k| self.func.emit(blk, info, Op::Extract(sum, k)))
    }

    fn sub_u64_pair(&mut self, blk: BlockId, a: Long, b: Long) -> Long {
        let info = self.like(&[a[0], a[1], b[0], b[1]]);
        let lo = self.bin(blk, info, BinOp::Sub, a[0], b[0]);
        let borrow = self.flag(blk, info, CmpOp::LtU32, a[0], b[0]);
        let hi = self.bin(blk, info, BinOp::Sub, a[1], b[1]);
        [lo, self.bin(blk, info, BinOp::Sub, hi, borrow)]
    }

    fn product(&mut self, blk: BlockId, info: ValInfo, a: Val, b: Val) -> Long {
        [BinOp::Mul, BinOp::MulHiU].map(|half| self.bin(blk, info, half, a, b))
    }

    pub(super) fn mul_u64_pair(&mut self, blk: BlockId, a: Long, b: Long) -> Long {
        let info = self.like(&[a[0], a[1], b[0], b[1]]);
        let [lo, carried] = self.product(blk, info, a[0], b[0]);
        let crossed = [(0, 1), (1, 0)].map(|(i, j)| self.bin(blk, info, BinOp::Mul, a[i], b[j]));
        let hi = self.bin(blk, info, BinOp::Add, carried, crossed[0]);
        [lo, self.bin(blk, info, BinOp::Add, hi, crossed[1])]
    }

    fn sign64(&mut self, blk: BlockId, x: Long) -> Val {
        let top = self.emit_const_s(blk, 31);
        self.dword(blk, BinOp::Ashr, x[1], top)
    }

    fn shift64(&mut self, blk: BlockId, op: u16, x: Long, by: Val) -> Result<Long, CompileError> {
        let left = op == spv::OPSHIFTLEFTLOGICAL;
        let down = match op {
            spv::OPSHIFTRIGHTARITHMETIC => BinOp::Ashr,
            _ => BinOp::Lshr,
        };
        let fill = |this: &mut Self| match down {
            BinOp::Ashr => this.sign64(blk, x),
            _ => this.emit_const_s(blk, 0),
        };
        let (from, into) = if left { (x[0], x[1]) } else { (x[1], x[0]) };
        let (out, back) = match left {
            true => (BinOp::Shl, BinOp::Lshr),
            false => (BinOp::Lshr, BinOp::Shl),
        };
        let keep = if left { BinOp::Shl } else { down };
        let pair = |near: Val, far: Val| if left { [far, near] } else { [near, far] };
        if let Some(&n) = self.consts.get(&by) {
            let c = |this: &mut Self, v: u32| this.emit_const_s(blk, v);
            let n = n & 63;
            return Ok(match n {
                0 => x,
                32.. => {
                    let k = c(self, n - 32);
                    pair(self.dword(blk, keep, from, k), fill(self))
                }
                _ => {
                    let (k, rest) = (c(self, n), c(self, 32 - n));
                    let moved = self.dword(blk, out, into, k);
                    let spilt = self.dword(blk, back, from, rest);
                    let kept = self.dword(blk, keep, from, k);
                    pair(self.dword(blk, BinOp::Or, moved, spilt), kept)
                }
            });
        }
        // A shift by 32 less the count is in two steps: by one, then by 31
        // less the count, which is the count's low five bits inverted.
        let one = self.emit_const_s(blk, 1);
        let rest = self.un(blk, self.like(&[by]), UnOp::Not, by);
        let spilt = self.dword(blk, back, from, one);
        let spilt = self.dword(blk, back, spilt, rest);
        let moved = self.dword(blk, out, into, by);
        let near = self.dword(blk, BinOp::Or, moved, spilt);
        let far = self.dword(blk, keep, from, by);
        let dword = self.emit_const_s(blk, 32);
        let zero = self.emit_const_s(blk, 0);
        let sixth = self.dword(blk, BinOp::And, by, dword);
        let info = match self.func.info(sixth).bank {
            Bank::Vgpr => self.func.vcc(),
            _ => ValInfo::SCC,
        };
        let whole = self
            .func
            .emit(blk, info, Op::Cmp(CmpOp::NeU32, sixth, zero));
        let near = self.choose(blk, whole, far, near)?;
        let fill = fill(self);
        let far = self.choose(blk, whole, fill, far)?;
        Ok(pair(near, far))
    }

    pub(super) fn choose(
        &mut self,
        blk: BlockId,
        c: Val,
        t: Val,
        f: Val,
    ) -> Result<Val, CompileError> {
        let bank = |v| self.func.info(v).bank;
        if bank(c) == Bank::Scc && bank(t) == Bank::Sgpr && bank(f) == Bank::Sgpr {
            let c = self.scc_cond(blk, c)?;
            return Ok(self.select(blk, ValInfo::S1, c, t, f));
        }
        let c = self.ensure_vcc(blk, c);
        let f = self.ensure_vgpr(blk, f);
        Ok(self.select(blk, ValInfo::V1, c, t, f))
    }

    /// Equal high dwords leave it to the low ones, which are unsigned:
    /// flipping their top bits makes a signed comparison order them.
    pub(super) fn compare64(
        &mut self,
        blk: BlockId,
        op: u16,
        a: Long,
        b: Long,
    ) -> Result<Val, CompileError> {
        let both = match op {
            spv::OPIEQUAL => Some(spv::OPLOGICALAND),
            spv::OPINOTEQUAL => Some(spv::OPLOGICALOR),
            _ => None,
        };
        if let Some(both) = both {
            let [low, high] = [0, 1].map(|k| self.lower_bin_elem(blk, op, a[k], b[k]));
            return self.lower_bin_elem(blk, both, low?, high?);
        }
        let signed = matches!(
            op,
            spv::OPSLESSTHAN
                | spv::OPSLESSTHANEQUAL
                | spv::OPSGREATERTHAN
                | spv::OPSGREATERTHANEQUAL
        );
        let level = self.lower_bin_elem(blk, spv::OPIEQUAL, a[1], b[1])?;
        let [a, b] = [a, b].map(|[low, high]| {
            let low = match signed {
                true => {
                    let top = self.emit_const_s(blk, 1 << 31);
                    self.dword(blk, BinOp::Xor, low, top)
                }
                false => low,
            };
            self.choose(blk, level, low, high)
        });
        self.lower_bin_elem(blk, op, a?, b?)
    }
}
