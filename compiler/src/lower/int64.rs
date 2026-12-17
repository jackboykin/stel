use alloc::format;
use alloc::vec::Vec;

use super::{LowerCtx, LoweredVal, moves, need_op, need_result, unsupported};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, Phi, Term, UnOp, Val, ValInfo};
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
        mut blk: BlockId,
        inst: &SpvInst,
    ) -> Result<BlockId, CompileError> {
        let what = "a 64-bit integer instruction";
        let res = need_result(inst, what)?;
        struct LongOpSpec<'a> {
            op: u16,
            glsl: u32,
            ids: &'a [u32],
        }
        let LongOpSpec { op, glsl, ids } = match inst.opcode {
            spv::OPEXTINST => LongOpSpec {
                op: 0,
                glsl: need_op(&inst.operands, 1, what)?,
                ids: &inst.operands[2..],
            },
            op => LongOpSpec {
                op,
                glsl: 0,
                ids: &inst.operands[..],
            },
        };
        let mut args = Vec::with_capacity(ids.len());
        for &id in ids {
            args.push(self.longs(blk, id)?);
        }
        let arg = |i: usize| args.get(i).ok_or_else(|| unsupported(inst.opcode));
        let a = arg(0)?;
        let mut out = Vec::new();
        match (op, glsl) {
            (spv::OPSNEGATE, _) => {
                let zero = self.emit_const_s(blk, 0);
                for &x in a {
                    out.extend(self.sub_u64_pair(blk, [zero; 2], x));
                }
            }
            (spv::OPBITREVERSE, _) => {
                for &[low, high] in a {
                    for x in [high, low] {
                        out.push(self.un(blk, self.like(&[x]), UnOp::BitReverse, x));
                    }
                }
            }
            (spv::OPNOT, _) => {
                for x in a.iter().flatten() {
                    out.push(self.un(blk, self.like(&[*x]), UnOp::Not, *x));
                }
            }
            (_, spv::GLSL_STD_450_SABS) => {
                for &x in a {
                    let sign = self.sign64(blk, x);
                    out.extend(self.negated_where64(blk, x, sign));
                }
            }
            (_, spv::GLSL_STD_450_SSIGN) => {
                let zero = self.emit_const_s(blk, 0);
                for &x in a {
                    let sign = self.sign64(blk, x);
                    let bits = self.dword(blk, BinOp::Or, x[0], x[1]);
                    let some = self.flag(blk, self.like(&x), CmpOp::NeU32, bits, zero);
                    out.push(self.dword(blk, BinOp::Or, sign, some));
                    out.push(sign);
                }
            }
            (
                spv::OPSHIFTLEFTLOGICAL | spv::OPSHIFTRIGHTLOGICAL | spv::OPSHIFTRIGHTARITHMETIC,
                _,
            ) => {
                let wide = self.is_int64_id(ids[0]);
                for (&x, &[by, _]) in a.iter().zip(arg(1)?) {
                    match wide {
                        true => out.extend(self.shift64(blk, op, x, by)?),
                        false => out.push(self.lower_bin_elem(blk, op, x[0], by)?),
                    }
                }
            }
            (spv::OPBITWISEAND | spv::OPBITWISEOR | spv::OPBITWISEXOR, _) => {
                for (x, y) in a.iter().zip(arg(1)?) {
                    out.push(self.lower_bin_elem(blk, op, x[0], y[0])?);
                    out.push(self.lower_bin_elem(blk, op, x[1], y[1])?);
                }
            }
            (spv::OPIADD | spv::OPISUB | spv::OPIMUL, _) => {
                for (&x, &y) in a.iter().zip(arg(1)?) {
                    out.extend(match op {
                        spv::OPIADD => self.add_u64_pair(blk, x, y),
                        spv::OPISUB => self.sub_u64_pair(blk, x, y),
                        _ => self.mul_u64_pair(blk, x, y),
                    });
                }
            }
            (spv::OPUDIV | spv::OPSDIV | spv::OPUMOD | spv::OPSREM | spv::OPSMOD, _) => {
                for (&x, &y) in a.iter().zip(arg(1)?) {
                    let (after, q) = self.divide64(blk, op, x, y);
                    blk = after;
                    out.extend(q);
                }
            }
            (
                spv::OPIADDCARRY | spv::OPISUBBORROW | spv::OPUMULEXTENDED | spv::OPSMULEXTENDED,
                _,
            ) => {
                let mut high = Vec::new();
                let zero = self.emit_const_s(blk, 0);
                for (&x, &y) in a.iter().zip(arg(1)?) {
                    let (l, h) = match op {
                        spv::OPIADDCARRY => {
                            let sum = self.add_u64_pair(blk, x, y);
                            (sum, [self.below(blk, sum, x), zero])
                        }
                        spv::OPISUBBORROW => {
                            let left = self.sub_u64_pair(blk, x, y);
                            (left, [self.below(blk, x, y), zero])
                        }
                        _ => self.product64(blk, x, y, op == spv::OPSMULEXTENDED),
                    };
                    out.extend(l);
                    high.extend(h);
                }
                out.extend(high);
            }
            (
                _,
                spv::GLSL_STD_450_UMIN
                | spv::GLSL_STD_450_SMIN
                | spv::GLSL_STD_450_UMAX
                | spv::GLSL_STD_450_SMAX,
            ) => {
                let signed = matches!(glsl, spv::GLSL_STD_450_SMIN | spv::GLSL_STD_450_SMAX);
                let least = matches!(glsl, spv::GLSL_STD_450_UMIN | spv::GLSL_STD_450_SMIN);
                for (&x, &y) in a.iter().zip(arg(1)?) {
                    out.extend(self.extreme64(blk, signed, least, x, y)?);
                }
            }
            (_, spv::GLSL_STD_450_UCLAMP | spv::GLSL_STD_450_SCLAMP) => {
                let signed = glsl == spv::GLSL_STD_450_SCLAMP;
                for ((&x, &low), &high) in a.iter().zip(arg(1)?).zip(arg(2)?) {
                    let raised = self.extreme64(blk, signed, false, x, low)?;
                    out.extend(self.extreme64(blk, signed, true, raised, high)?);
                }
            }
            // An exponent past a dword takes any float past its range, as the
            // dword's own end does.
            (_, spv::GLSL_STD_450_LDEXP) => {
                let (top, most) = (
                    self.emit_const_s(blk, 31),
                    self.emit_const_s(blk, i32::MAX as u32),
                );
                for (&[x, _], &e) in a.iter().zip(arg(1)?) {
                    let low_sign = self.dword(blk, BinOp::Ashr, e[0], top);
                    let fits = self.lower_bin_elem(blk, spv::OPIEQUAL, e[1], low_sign)?;
                    let sign = self.sign64(blk, e);
                    let end = self.dword(blk, BinOp::Xor, sign, most);
                    let e = self.choose(blk, fits, e[0], end)?;
                    out.push(self.bin(blk, ValInfo::V1, BinOp::Ldexp, x, e));
                }
            }
            (_, 0) => {
                for (&x, &y) in a.iter().zip(arg(1)?) {
                    out.push(self.compare64(blk, op, x, y)?);
                }
            }
            _ => {
                return Err(CompileError::new(format!(
                    "unsupported GLSL.std.450 op {glsl}"
                )));
            }
        }
        self.set_val(res, LoweredVal::from_components(out));
        Ok(blk)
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

    fn below(&mut self, blk: BlockId, a: Long, b: Long) -> Val {
        let info = self.like(&[a[0], a[1], b[0], b[1]]);
        let high = self.flag(blk, info, CmpOp::LtU32, a[1], b[1]);
        let level = self.flag(blk, info, CmpOp::EqU32, a[1], b[1]);
        let low = self.flag(blk, info, CmpOp::LtU32, a[0], b[0]);
        let low = self.bin(blk, info, BinOp::And, level, low);
        self.bin(blk, info, BinOp::Or, high, low)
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

    fn product64(&mut self, blk: BlockId, a: Long, b: Long, signed: bool) -> (Long, Long) {
        let info = self.like(&[a[0], a[1], b[0], b[1]]);
        let zero = self.emit_const_s(blk, 0);
        let [lo, carried] = self.product(blk, info, a[0], b[0]);
        let mut high = self.product(blk, info, a[1], b[1]);
        let mut mid = carried;
        for (i, j) in [(0, 1), (1, 0)] {
            let crossed = self.product(blk, info, a[i], b[j]);
            let [low, carried] = self.add_u64_pair(blk, [mid, zero], crossed);
            mid = low;
            high = self.add_u64_pair(blk, high, [carried, zero]);
        }
        if signed {
            for (x, y) in [(a, b), (b, a)] {
                let sign = self.sign64(blk, x);
                let taken = y.map(|half| self.dword(blk, BinOp::And, half, sign));
                high = self.sub_u64_pair(blk, high, taken);
            }
        }
        ([lo, mid], high)
    }

    pub(super) fn sign64(&mut self, blk: BlockId, x: Long) -> Val {
        let top = self.emit_const_s(blk, 31);
        self.dword(blk, BinOp::Ashr, x[1], top)
    }

    pub(super) fn negated_where64(&mut self, blk: BlockId, x: Long, sign: Val) -> Long {
        let flipped = x.map(|half| self.dword(blk, BinOp::Xor, half, sign));
        self.sub_u64_pair(blk, flipped, [sign; 2])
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

    pub(super) fn extreme64(
        &mut self,
        blk: BlockId,
        signed: bool,
        least: bool,
        a: Long,
        b: Long,
    ) -> Result<Long, CompileError> {
        let lt = if signed {
            spv::OPSLESSTHAN
        } else {
            spv::OPULESSTHAN
        };
        let met = self.compare64(blk, lt, a, b)?;
        let met = match self.func.info(met).bank {
            Bank::Sgpr => self.ensure_bank(blk, met, Bank::Scc),
            _ => met,
        };
        let (t, f) = if least { (a, b) } else { (b, a) };
        Ok([
            self.choose(blk, met, t[0], f[0])?,
            self.choose(blk, met, t[1], f[1])?,
        ])
    }

    /// The high dwords decide, signed as `op` is; equal, the low ones, unsigned.
    pub(super) fn compare64(
        &mut self,
        blk: BlockId,
        op: u16,
        a: Long,
        b: Long,
    ) -> Result<Val, CompileError> {
        struct Cmp64Ops {
            high: u16,
            low: u16,
            both: u16,
        }
        let Cmp64Ops { high, low, both } = match op {
            spv::OPIEQUAL => Cmp64Ops {
                high: op,
                low: op,
                both: spv::OPLOGICALAND,
            },
            spv::OPINOTEQUAL => Cmp64Ops {
                high: op,
                low: op,
                both: spv::OPLOGICALOR,
            },
            spv::OPULESSTHAN | spv::OPULESSTHANEQUAL => Cmp64Ops {
                high: spv::OPULESSTHAN,
                low: op,
                both: 0,
            },
            spv::OPUGREATERTHAN | spv::OPUGREATERTHANEQUAL => Cmp64Ops {
                high: spv::OPUGREATERTHAN,
                low: op,
                both: 0,
            },
            spv::OPSLESSTHAN => Cmp64Ops {
                high: op,
                low: spv::OPULESSTHAN,
                both: 0,
            },
            spv::OPSLESSTHANEQUAL => Cmp64Ops {
                high: spv::OPSLESSTHAN,
                low: spv::OPULESSTHANEQUAL,
                both: 0,
            },
            spv::OPSGREATERTHAN => Cmp64Ops {
                high: op,
                low: spv::OPUGREATERTHAN,
                both: 0,
            },
            spv::OPSGREATERTHANEQUAL => Cmp64Ops {
                high: spv::OPSGREATERTHAN,
                low: spv::OPUGREATERTHANEQUAL,
                both: 0,
            },
            _ => return Err(unsupported(op)),
        };
        let high = self.lower_bin_elem(blk, high, a[1], b[1])?;
        let low = self.lower_bin_elem(blk, low, a[0], b[0])?;
        if both != 0 {
            return self.lower_bin_elem(blk, both, low, high);
        }
        let level = self.lower_bin_elem(blk, spv::OPIEQUAL, a[1], b[1])?;
        let low = self.lower_bin_elem(blk, spv::OPLOGICALAND, level, low)?;
        self.lower_bin_elem(blk, spv::OPLOGICALOR, high, low)
    }

    fn divide64(&mut self, blk: BlockId, op: u16, n: Long, d: Long) -> (BlockId, Long) {
        if matches!(op, spv::OPUDIV | spv::OPUMOD) {
            let DivU64Result { done, quo, rem } = self.divide_u64(blk, n, d);
            return (done, if op == spv::OPUDIV { quo } else { rem });
        }
        let (sn, sd) = (self.sign64(blk, n), self.sign64(blk, d));
        let un = self.negated_where64(blk, n, sn);
        let ud = self.negated_where64(blk, d, sd);
        let DivU64Result {
            done: blk,
            quo,
            rem,
        } = self.divide_u64(blk, un, ud);
        if op == spv::OPSDIV {
            let differ = self.dword(blk, BinOp::Xor, sn, sd);
            return (blk, self.negated_where64(blk, quo, differ));
        }
        let rem = self.negated_where64(blk, rem, sn);
        if op == spv::OPSREM {
            return (blk, rem);
        }
        let zero = self.emit_const_s(blk, 0);
        let bits = self.dword(blk, BinOp::Or, rem[0], rem[1]);
        let some = self.flag(blk, self.like(&rem), CmpOp::NeU32, bits, zero);
        let signs = self.dword(blk, BinOp::Xor, rem[1], d[1]);
        let top = self.emit_const_s(blk, 31);
        let differ = self.dword(blk, BinOp::Lshr, signs, top);
        let moves = self.dword(blk, BinOp::And, some, differ);
        let mask = self.dword(blk, BinOp::Sub, zero, moves);
        let moved = d.map(|half| self.dword(blk, BinOp::And, half, mask));
        (blk, self.add_u64_pair(blk, rem, moved))
    }

    /// The quotient and remainder of `n` by `d`, unsigned, by 64 rounds of
    /// shift and subtract.
    fn divide_u64(&mut self, blk: BlockId, n: Long, d: Long) -> DivU64Result {
        let info = self.like(&[n[0], n[1], d[0], d[1]]);
        let [hdr, body, done] = [(); 3].map(|()| self.func.new_block());
        for (from, to) in [(blk, hdr), (hdr, body), (hdr, done), (body, hdr)] {
            self.add_ir_pred(to, from);
            self.lpred(to, from);
        }
        let zero = self.emit_const_s(blk, 0);
        let rounds = self.emit_const_s(blk, 64);
        let start = [n[0], n[1], zero, zero].map(|v| match info.bank {
            Bank::Vgpr => self.ensure_vgpr(blk, v),
            _ => v,
        });
        self.func.blocks[blk.0].term = Term::Branch(hdr);

        let left = self.func.new_val(ValInfo::S1);
        let none = self.emit_const_s(hdr, 0);
        let more = self
            .func
            .emit(hdr, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, left, none));
        self.func.blocks[hdr.0].term = Term::CondBranchScc {
            cond: more,
            if_true: body,
            if_false: done,
        };

        let [ql, qh, rl, rh] = [(); 4].map(|()| self.func.new_val(info));
        let one = self.emit_const_s(body, 1);
        let top = self.emit_const_s(body, 31);
        let left_next = self.bin(body, ValInfo::S1, BinOp::Sub, left, one);
        let over = self.bin(body, info, BinOp::Lshr, rh, top);
        let up = |this: &mut Self, x: Val, below: Val| {
            let x = this.bin(body, info, BinOp::Shl, x, one);
            let carried = this.bin(body, info, BinOp::Lshr, below, top);
            this.bin(body, info, BinOp::Or, x, carried)
        };
        let rem = [up(self, rl, qh), up(self, rh, rl)];
        let qh_next = up(self, qh, ql);
        let ql_up = self.bin(body, info, BinOp::Shl, ql, one);
        let short = self.below(body, rem, d);
        let holds = self.bin(body, info, BinOp::Xor, short, one);
        let holds = self.bin(body, info, BinOp::Or, holds, over);
        let zero = self.emit_const_s(body, 0);
        let mask = self.bin(body, info, BinOp::Sub, zero, holds);
        let given = d.map(|half| self.bin(body, info, BinOp::And, half, mask));
        let [rl_next, rh_next] = self.sub_u64_pair(body, rem, given);
        let ql_next = self.bin(body, info, BinOp::Or, ql_up, holds);

        let phi = |dst, first, next| Phi {
            dst,
            incoming: Vec::from([(blk, first), (body, next)]),
        };
        self.func.blocks[hdr.0].phis.extend([
            phi(left, rounds, left_next),
            phi(ql, start[0], ql_next),
            phi(qh, start[1], qh_next),
            phi(rl, start[2], rl_next),
            phi(rh, start[3], rh_next),
        ]);
        self.func.blocks[body.0].term = Term::Branch(hdr);
        for b in [hdr, body, done] {
            self.enter(b);
        }
        DivU64Result {
            done,
            quo: [ql, qh],
            rem: [rl, rh],
        }
    }
}

struct DivU64Result {
    done: BlockId,
    quo: Long,
    rem: Long,
}
