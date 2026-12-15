use alloc::format;
use alloc::vec::Vec;
use core::cmp::Ordering;

use super::{LowerCtx, LoweredVal, name, need_op, need_result};
use crate::ir::{Bank, BinOp, BlockId, CmpOp, Op, Phi, Term, UnOp, Val, ValInfo};
use crate::record::CompileError;
use crate::spirv::{SpvInst, SpvType};
use crate::spirv_defs as spv;

#[derive(Clone, Copy)]
pub(super) enum Unit {
    Int(i64),
    Float(f64),
}

impl Unit {
    fn dwords(self, bits: u32) -> [u32; 2] {
        let v = match self {
            Unit::Int(k) => k.clamp(i64::MIN >> (64 - bits), i64::MAX >> (64 - bits)) as u64,
            Unit::Float(k) if bits == 64 => k.to_bits(),
            Unit::Float(k) => (k as f32).to_bits().into(),
        };
        [v as u32, (v >> 32) as u32]
    }
}

/// The operation a subgroup arithmetic instruction folds the lanes with, and
/// its unit.
pub(super) fn fold(op: u16) -> Option<(BinOp, Unit)> {
    use Unit::{Float, Int};
    Some(match op {
        spv::OPGROUPNONUNIFORMIADD => (BinOp::Add, Int(0)),
        spv::OPGROUPNONUNIFORMFADD => (BinOp::AddF, Float(0.0)),
        spv::OPGROUPNONUNIFORMIMUL => (BinOp::Mul, Int(1)),
        spv::OPGROUPNONUNIFORMFMUL => (BinOp::MulF, Float(1.0)),
        spv::OPGROUPNONUNIFORMSMIN => (BinOp::MinI, Int(i64::MAX)),
        spv::OPGROUPNONUNIFORMUMIN => (BinOp::MinU, Int(-1)),
        spv::OPGROUPNONUNIFORMFMIN => (BinOp::MinF, Float(f64::INFINITY)),
        spv::OPGROUPNONUNIFORMSMAX => (BinOp::MaxI, Int(i64::MIN)),
        spv::OPGROUPNONUNIFORMUMAX => (BinOp::MaxU, Int(0)),
        spv::OPGROUPNONUNIFORMFMAX => (BinOp::MaxF, Float(f64::NEG_INFINITY)),
        // A truth value folds as 0 or 1.
        spv::OPGROUPNONUNIFORMBITWISEAND | spv::OPGROUPNONUNIFORMLOGICALAND => {
            (BinOp::And, Int(-1))
        }
        spv::OPGROUPNONUNIFORMBITWISEOR | spv::OPGROUPNONUNIFORMLOGICALOR => (BinOp::Or, Int(0)),
        spv::OPGROUPNONUNIFORMBITWISEXOR | spv::OPGROUPNONUNIFORMLOGICALXOR => (BinOp::Xor, Int(0)),
        _ => return None,
    })
}

impl LowerCtx<'_> {
    /// Folds a value over the lanes that are on, in lane order. Lanes that
    /// are off take no part, whatever their registers hold. Returns the
    /// block the loop leaves to.
    pub(super) fn arithmetic(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<BlockId, CompileError> {
        if self.scope(inst, 0)? != spv::SCOPE_SUBGROUP {
            return Err(CompileError::new(
                "a subgroup operation wider than the subgroup",
            ));
        }
        let what = name(inst.opcode);
        let res = need_result(inst, what)?;
        let group = need_op(&inst.operands, 1, what)?;
        if !matches!(
            group,
            spv::GROUP_OP_REDUCE | spv::GROUP_OP_INCLUSIVESCAN | spv::GROUP_OP_EXCLUSIVESCAN
        ) {
            return Err(CompileError::new(format!(
                "group operation {group} is not lowered"
            )));
        }
        let (op, unit) = fold(inst.opcode).ok_or_else(|| CompileError::new("not a fold"))?;
        let ty = inst
            .ty
            .ok_or_else(|| CompileError::new("a fold without a type"))?;
        let truth = self.is_bool(ty);
        let bits = self.float_bits(ty).or(self.int_bits(ty)).unwrap_or(32);
        let double = self.float_bits(ty) == Some(64);
        let unit = unit.dwords(bits);
        let unit = &unit[..if bits == 64 { 2 } else { 1 }];
        let x = self.get_val(blk, need_op(&inst.operands, 2, what)?)?;
        let mut xs = Vec::new();
        for c in x.as_components()? {
            match double {
                true => xs.extend(self.dwords(blk, c)),
                false => xs.push(self.lane_word(blk, c, truth)?),
            }
        }
        let (done, folded) = self.fold_lanes(blk, &xs, op, unit, group)?;
        let want = self.bank_of(res);
        let out = match double {
            true => (folded.as_chunks::<2>().0.iter())
                .map(|&[low, high]| self.double(done, low, high))
                .collect(),
            false => folded
                .into_iter()
                .map(|v| match truth {
                    true => self.ensure_vcc(done, v),
                    false => self.ensure_bank(done, v, want),
                })
                .collect::<Vec<Val>>(),
        };
        self.set_val(res, LoweredVal::from_components(out));
        Ok(done)
    }

    fn step(
        &mut self,
        blk: BlockId,
        op: BinOp,
        a: &[Val],
        b: &[Val],
    ) -> Result<Vec<Val>, CompileError> {
        let (&[a0, a1], &[b0, b1]) = (a, b) else {
            let each = a.iter().zip(b);
            return Ok(each
                .map(|(&a, &b)| self.bin(blk, ValInfo::V1, op, a, b))
                .collect());
        };
        let (a, b) = ([a0, a1], [b0, b1]);
        let signed = matches!(op, BinOp::MinI | BinOp::MaxI);
        let out = match op {
            BinOp::Add => self.add_u64_pair(blk, a, b),
            BinOp::Mul => self.mul_u64_pair(blk, a, b),
            BinOp::MinI | BinOp::MinU => self.extreme64(blk, signed, true, a, b)?,
            BinOp::MaxI | BinOp::MaxU => self.extreme64(blk, signed, false, a, b)?,
            BinOp::And | BinOp::Or | BinOp::Xor => {
                [0, 1].map(|k| self.bin(blk, ValInfo::V1, op, a[k], b[k]))
            }
            _ => {
                let (a, b) = (self.double(blk, a0, a1), self.double(blk, b0, b1));
                let folded = self.bin(blk, ValInfo::V2, op, a, b);
                self.dwords(blk, folded)
            }
        };
        Ok(out.to_vec())
    }

    /// Folds `xs` over the lanes that are on, in lane order: the block the
    /// loop leaves to, and the fold's dwords.
    fn fold_lanes(
        &mut self,
        blk: BlockId,
        xs: &[Val],
        op: BinOp,
        unit: &[u32],
        group: u32,
    ) -> Result<(BlockId, Vec<Val>), CompileError> {
        let [hdr, body, done] = [(); 3].map(|()| self.func.new_block());
        for (from, to) in [(blk, hdr), (hdr, body), (hdr, done), (body, hdr)] {
            self.add_ir_pred(to, from);
            self.lpred(to, from);
        }
        let left = self.func.emit(blk, self.func.mask(), Op::ExecRead);
        let unit = unit.iter().map(|&u| {
            let u = self.emit_const_s(blk, u);
            self.func.emit(blk, ValInfo::V1, Op::Copy(u))
        });
        let unit = unit.collect::<Vec<Val>>();
        self.func.blocks[blk.0].term = Term::Branch(hdr);

        let lanes = self.func.mask();
        let rest = self.func.new_val(lanes);
        let zero = self.emit_const_lanes(hdr, 0);
        let more = self
            .func
            .emit(hdr, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, rest, zero));
        self.func.blocks[hdr.0].term = Term::CondBranchScc {
            cond: more,
            if_true: body,
            if_false: done,
        };
        let lane = self.func.emit(body, ValInfo::S1, Op::Un(UnOp::Ctz, rest));
        let one = self.emit_const_lanes(body, 1);
        let bit = self.func.emit(body, lanes, Op::Bin(BinOp::Shl, one, lane));
        let rest_next = self
            .func
            .emit(body, lanes, Op::Bin(BinOp::AndN2, rest, bit));
        let mut phis = Vec::from([Phi {
            dst: rest,
            incoming: Vec::from([(blk, left), (body, rest_next)]),
        }]);
        let here = (group != spv::GROUP_OP_REDUCE).then(|| {
            let me = self.func.emit(body, ValInfo::V1, Op::LaneId);
            self.func
                .emit(body, self.func.vcc(), Op::Cmp(CmpOp::EqU32, me, lane))
        });
        let mut out = Vec::with_capacity(xs.len());
        for x in xs.chunks_exact(unit.len()) {
            let acc = unit.iter().map(|_| self.func.new_val(ValInfo::V1));
            let acc = acc.collect::<Vec<Val>>();
            let got = x.iter().map(|&src| {
                self.func
                    .emit(body, ValInfo::S1, Op::ReadLane { src, lane })
            });
            let got = got.collect::<Vec<Val>>();
            let acc_next = self.step(body, op, &acc, &got)?;
            for ((&dst, &unit), &next) in acc.iter().zip(&unit).zip(&acc_next) {
                phis.push(Phi {
                    dst,
                    incoming: Vec::from([(blk, unit), (body, next)]),
                });
            }
            let Some(here) = here else {
                out.extend(acc);
                continue;
            };
            // The lane being visited keeps the fold up to it, with or
            // without its own value.
            let mine = if group == spv::GROUP_OP_INCLUSIVESCAN {
                acc_next
            } else {
                acc
            };
            for mine in mine {
                let scan = self.func.new_val(ValInfo::V1);
                let undef = self.func.emit(blk, ValInfo::V1, Op::Undef);
                let scan_next = self.select(body, ValInfo::V1, here, mine, scan);
                phis.push(Phi {
                    dst: scan,
                    incoming: Vec::from([(blk, undef), (body, scan_next)]),
                });
                out.push(scan);
            }
        }
        self.func.blocks[hdr.0].phis.extend(phis);
        self.func.blocks[body.0].term = Term::Branch(hdr);
        for b in [hdr, body, done] {
            self.enter(b);
        }
        Ok((done, out))
    }

    /// `OpGroupNonUniformShuffle` and its kin: each lane takes the value as
    /// the lane it names holds it. A lane named past the wave or off gives
    /// what SPIR-V leaves undefined.
    pub(super) fn shuffle(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        if self.scope(inst, 0)? != spv::SCOPE_SUBGROUP {
            return Err(CompileError::new("a shuffle wider than the subgroup"));
        }
        let what = name(inst.opcode);
        let x = self.get_val(blk, need_op(&inst.operands, 1, what)?)?;
        let by = self.index(blk, need_op(&inst.operands, 2, what)?)?;
        let by = self.ensure_vgpr(blk, by);
        let lane = match inst.opcode {
            spv::OPGROUPNONUNIFORMSHUFFLE => by,
            op => {
                let me = self.func.emit(blk, ValInfo::V1, Op::LaneId);
                let bop = match op {
                    spv::OPGROUPNONUNIFORMSHUFFLEXOR => BinOp::Xor,
                    spv::OPGROUPNONUNIFORMSHUFFLEUP => BinOp::Sub,
                    _ => BinOp::Add,
                };
                self.bin(blk, ValInfo::V1, bop, me, by)
            }
        };
        let two = self.emit_const_s(blk, 2);
        let addr = self.bin(blk, ValInfo::V1, BinOp::Shl, lane, two);
        let ty = inst
            .ty
            .ok_or_else(|| CompileError::new("a shuffle without a type"))?;
        let truth = self.is_bool(ty);
        let parts = x.as_components()?;
        let moved = parts
            .into_iter()
            .map(|c| self.read_lane(blk, addr, c, truth));
        Ok(LoweredVal::from_components(
            moved.collect::<Result<Vec<Val>, _>>()?,
        ))
    }

    fn lane_word(&mut self, blk: BlockId, x: Val, truth: bool) -> Result<Val, CompileError> {
        let x = if truth { self.ensure_vcc(blk, x) } else { x };
        let x = self.ensure_vgpr(blk, x);
        if self.func.info(x).width != 1 {
            return Err(CompileError::new("a subgroup operation on a 64-bit value"));
        }
        Ok(x)
    }

    fn read_lane(
        &mut self,
        blk: BlockId,
        addr: Val,
        x: Val,
        truth: bool,
    ) -> Result<Val, CompileError> {
        let data = self.lane_word(blk, x, truth)?;
        let got = self
            .func
            .emit(blk, ValInfo::V1, Op::Bpermute { addr, data });
        Ok(if truth {
            self.ensure_vcc(blk, got)
        } else {
            got
        })
    }

    pub(super) fn ballot(
        &mut self,
        blk: BlockId,
        inst: &SpvInst,
    ) -> Result<LoweredVal, CompileError> {
        if self.scope(inst, 0)? != spv::SCOPE_SUBGROUP {
            return Err(CompileError::new("a ballot wider than the subgroup"));
        }
        let what = name(inst.opcode);
        let res = need_result(inst, what)?;
        let ty = inst
            .ty
            .ok_or_else(|| CompileError::new("a ballot without a type"))?;
        let op = inst.opcode;
        let counts = op == spv::OPGROUPNONUNIFORMBALLOTBITCOUNT;
        let arg = need_op(&inst.operands, 1 + usize::from(counts), what)?;
        let x = self.get_val(blk, arg)?.as_components()?;
        let &first = x
            .first()
            .ok_or_else(|| CompileError::new("a ballot of nothing"))?;
        let want = self.bank_of(res);
        let out = match op {
            spv::OPGROUPNONUNIFORMALL
            | spv::OPGROUPNONUNIFORMANY
            | spv::OPGROUPNONUNIFORMALLEQUAL => {
                let yes = match op {
                    spv::OPGROUPNONUNIFORMALLEQUAL => {
                        let of = self.ty_of(arg)?;
                        self.equal_to_first(blk, &x, of)?
                    }
                    _ => self.lanes_where(blk, first),
                };
                let (cmp, than) = match op {
                    spv::OPGROUPNONUNIFORMANY => (CmpOp::NeU32, self.emit_const_lanes(blk, 0)),
                    _ => (
                        CmpOp::EqU32,
                        self.func.emit(blk, self.func.mask(), Op::ExecRead),
                    ),
                };
                let scc = self.func.emit(blk, ValInfo::SCC, Op::Cmp(cmp, yes, than));
                Vec::from([self.ensure_vcc(blk, scc)])
            }
            spv::OPGROUPNONUNIFORMBROADCAST | spv::OPGROUPNONUNIFORMBROADCASTFIRST => {
                let lane = match op {
                    spv::OPGROUPNONUNIFORMBROADCAST => {
                        let id = need_op(&inst.operands, 2, what)?;
                        let id = self.index(blk, id)?;
                        Some(self.ensure_bank(blk, id, Bank::Sgpr))
                    }
                    _ => None,
                };
                self.broadcast(blk, &x, lane, ty, want)?
            }
            spv::OPGROUPNONUNIFORMBALLOT => {
                let lanes = self.lanes_where(blk, first);
                let mut words = self.lane_words(blk, lanes);
                let zero = self.emit_const_s(blk, 0);
                words.resize(4, zero);
                words
                    .into_iter()
                    .map(|w| self.ensure_bank(blk, w, want))
                    .collect()
            }
            spv::OPGROUPNONUNIFORMINVERSEBALLOT => {
                let mine = self.lane_mask(blk, spv::BUILTIN_SUBGROUPEQMASK)?;
                Vec::from([self.has_bit(blk, &x, &mine)])
            }
            spv::OPGROUPNONUNIFORMBALLOTBITEXTRACT => {
                let idx = need_op(&inst.operands, 2, what)?;
                let idx = self.index(blk, idx)?;
                let idx = self.ensure_vgpr(blk, idx);
                let five = self.emit_const_s(blk, 5);
                let at = self.bin(blk, ValInfo::V1, BinOp::Lshr, idx, five);
                let w = self.pick(blk, &x, at)?;
                let one = self.emit_const_s(blk, 1);
                let bit = self.bin(blk, ValInfo::V1, BinOp::Shl, one, idx);
                Vec::from([self.has_bit(blk, &[w], &[bit])])
            }
            spv::OPGROUPNONUNIFORMBALLOTBITCOUNT => {
                let group = need_op(&inst.operands, 1, what)?;
                let upto = match group {
                    spv::GROUP_OP_REDUCE => None,
                    spv::GROUP_OP_INCLUSIVESCAN => Some(spv::BUILTIN_SUBGROUPLEMASK),
                    spv::GROUP_OP_EXCLUSIVESCAN => Some(spv::BUILTIN_SUBGROUPLTMASK),
                    _ => {
                        return Err(CompileError::new(format!(
                            "group operation {group} is not lowered"
                        )));
                    }
                };
                let counts = match upto {
                    Some(mask) => {
                        let mask = self.lane_mask(blk, mask)?;
                        let count = |(&w, &mask)| {
                            let w = self.bin(blk, ValInfo::V1, BinOp::And, w, mask);
                            self.un(blk, ValInfo::V1, UnOp::BitCount, w)
                        };
                        x.iter().zip(&mask).map(count).collect::<Vec<Val>>()
                    }
                    None => {
                        let words = self.ballot_words(&x);
                        let count = |&w| self.word_op(blk, UnOp::BitCount, w);
                        words.iter().map(count).collect()
                    }
                };
                let add = |this: &mut Self, sum, n| {
                    let info = this.func.info(sum);
                    this.bin(blk, info, BinOp::Add, sum, n)
                };
                let counted = (counts[1..].iter()).fold(counts[0], |sum, &n| add(self, sum, n));
                Vec::from([self.ensure_bank(blk, counted, want)])
            }
            spv::OPGROUPNONUNIFORMBALLOTFINDLSB => {
                let words = self.ballot_words(&x).to_vec();
                let mut lsb = None;
                for (k, &w) in words.iter().enumerate().rev() {
                    let at = self.word_op(blk, UnOp::Ctz, w);
                    let at = self.bit_of_word(blk, at, k);
                    lsb = Some(self.or_else(blk, w, at, lsb)?);
                }
                let lsb = lsb.ok_or_else(|| CompileError::new("a ballot of nothing"))?;
                Vec::from([self.ensure_bank(blk, lsb, want)])
            }
            spv::OPGROUPNONUNIFORMBALLOTFINDMSB => {
                let words = self.ballot_words(&x).to_vec();
                let mut msb = None;
                for (k, &w) in words.iter().enumerate() {
                    let clz = self.word_op(blk, UnOp::Clz, w);
                    let top = self.emit_const_s(blk, 31);
                    let info = self.func.info(clz);
                    let at = self.bin(blk, info, BinOp::Sub, top, clz);
                    let at = self.bit_of_word(blk, at, k);
                    msb = Some(self.or_else(blk, w, at, msb)?);
                }
                let msb = msb.ok_or_else(|| CompileError::new("a ballot of nothing"))?;
                Vec::from([self.ensure_bank(blk, msb, want)])
            }
            _ => return Err(CompileError::new("not a ballot")),
        };
        Ok(LoweredVal::from_components(out))
    }

    fn broadcast(
        &mut self,
        blk: BlockId,
        x: &[Val],
        lane: Option<Val>,
        ty: u32,
        want: Bank,
    ) -> Result<Vec<Val>, CompileError> {
        let truth = self.is_bool(ty);
        let mut out = Vec::with_capacity(x.len());
        for &c in x {
            let src = self.lane_word(blk, c, truth)?;
            let read = match lane {
                Some(lane) => Op::ReadLane { src, lane },
                None => Op::ReadFirstLane(src),
            };
            let got = self.func.emit(blk, ValInfo::S1, read);
            out.push(match truth {
                true => self.ensure_vcc(blk, got),
                false => self.ensure_bank(blk, got, want),
            });
        }
        Ok(out)
    }

    fn lanes_where(&mut self, blk: BlockId, p: Val) -> Val {
        let truth = self.ensure_vcc(blk, p);
        let lanes = self.lanes_of(blk, truth);
        let on = self.func.emit(blk, self.func.mask(), Op::ExecRead);
        self.func
            .emit(blk, self.func.mask(), Op::Bin(BinOp::And, lanes, on))
    }

    /// The lanes that are on whose `x` equals the first such lane's.
    /// Floats compare as floats, so a NaN equals nothing.
    fn equal_to_first(&mut self, blk: BlockId, x: &[Val], ty: u32) -> Result<Val, CompileError> {
        let truth = self.is_bool(ty);
        let cmp = match self.float_bits(ty) {
            Some(_) => CmpOp::EqF,
            None => CmpOp::EqU32,
        };
        let mut all = self.func.emit(blk, self.func.mask(), Op::ExecRead);
        for &c in x {
            let (c, first) = match self.is_double(c) {
                true => {
                    let [low, high] = self.dwords(blk, c).map(|w| self.first_lane(blk, w));
                    (c, self.double(blk, low, high))
                }
                false => {
                    let c = self.lane_word(blk, c, truth)?;
                    (c, self.first_lane(blk, c))
                }
            };
            let same = self.func.emit(blk, self.func.vcc(), Op::Cmp(cmp, c, first));
            let same = self.lanes_where(blk, same);
            all = self
                .func
                .emit(blk, self.func.mask(), Op::Bin(BinOp::And, all, same));
        }
        Ok(all)
    }

    fn first_lane(&mut self, blk: BlockId, x: Val) -> Val {
        self.func.emit(blk, ValInfo::S1, Op::ReadFirstLane(x))
    }

    fn ballot_words<'x>(&self, x: &'x [Val]) -> &'x [Val] {
        &x[..x.len().min(usize::from(self.func.wave.mask_dwords()))]
    }

    fn has_bit(&mut self, blk: BlockId, ws: &[Val], bits: &[Val]) -> Val {
        let mut hit = None;
        for (&w, &bit) in ws.iter().zip(bits) {
            let w = self.ensure_vgpr(blk, w);
            let here = self.bin(blk, ValInfo::V1, BinOp::And, w, bit);
            hit = Some(match hit {
                Some(hit) => self.bin(blk, ValInfo::V1, BinOp::Or, hit, here),
                None => here,
            });
        }
        let zero = self.emit_const_s(blk, 0);
        let hit = hit.unwrap_or(zero);
        self.func
            .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::NeU32, hit, zero))
    }

    fn bit_of_word(&mut self, blk: BlockId, at: Val, k: usize) -> Val {
        if k == 0 {
            return at;
        }
        let below = self.emit_const_s(blk, 32 * k as u32);
        let info = self.func.info(at);
        self.bin(blk, info, BinOp::Add, at, below)
    }

    fn or_else(
        &mut self,
        blk: BlockId,
        w: Val,
        at: Val,
        other: Option<Val>,
    ) -> Result<Val, CompileError> {
        let Some(other) = other else { return Ok(at) };
        let zero = self.emit_const_s(blk, 0);
        let any = match self.func.info(w).bank {
            Bank::Vgpr => self.func.vcc(),
            Bank::Sgpr | Bank::Vcc | Bank::Scc => ValInfo::SCC,
        };
        let any = self.func.emit(blk, any, Op::Cmp(CmpOp::NeU32, w, zero));
        self.choose(blk, any, at, other)
    }

    fn word_op(&mut self, blk: BlockId, op: UnOp, w: Val) -> Val {
        match self.func.info(w).bank {
            Bank::Vgpr => self.un(blk, ValInfo::V1, op, w),
            Bank::Sgpr | Bank::Vcc | Bank::Scc => {
                let w = self.ensure_bank(blk, w, Bank::Sgpr);
                self.un(blk, ValInfo::S1, op, w)
            }
        }
    }

    pub(super) fn lane_mask(
        &mut self,
        blk: BlockId,
        builtin: u32,
    ) -> Result<Vec<Val>, CompileError> {
        let me = self.func.emit(blk, ValInfo::V1, Op::LaneId);
        let all = self.emit_const_s(blk, u32::MAX);
        let one = self.emit_const_s(blk, 1);
        let zero = self.emit_const_s(blk, 0);
        let [own, under, over] = match builtin {
            spv::BUILTIN_SUBGROUPEQMASK => {
                let own = self.bin(blk, ValInfo::V1, BinOp::Shl, one, me);
                [own, zero, zero]
            }
            spv::BUILTIN_SUBGROUPGEMASK => {
                let own = self.bin(blk, ValInfo::V1, BinOp::Shl, all, me);
                [own, zero, all]
            }
            spv::BUILTIN_SUBGROUPGTMASK => {
                let above = self.emit_const_s(blk, !1);
                let own = self.bin(blk, ValInfo::V1, BinOp::Shl, above, me);
                [own, zero, all]
            }
            spv::BUILTIN_SUBGROUPLEMASK => {
                let top = self.emit_const_s(blk, 31);
                let by = self.bin(blk, ValInfo::V1, BinOp::Sub, top, me);
                let own = self.bin(blk, ValInfo::V1, BinOp::Lshr, all, by);
                [own, all, zero]
            }
            spv::BUILTIN_SUBGROUPLTMASK => {
                let bit = self.bin(blk, ValInfo::V1, BinOp::Shl, one, me);
                let own = self.bin(blk, ValInfo::V1, BinOp::Sub, bit, one);
                [own, all, zero]
            }
            _ => {
                return Err(CompileError::new(format!(
                    "builtin {builtin} is no lane mask"
                )));
            }
        };
        let five = self.emit_const_s(blk, 5);
        let mine = self.bin(blk, ValInfo::V1, BinOp::Lshr, me, five);
        let words = 0..usize::from(self.func.wave.mask_dwords());
        let word = |k: usize| {
            let held = words.clone().map(|lane_in| match k.cmp(&lane_in) {
                Ordering::Less => under,
                Ordering::Equal => own,
                Ordering::Greater => over,
            });
            self.pick(blk, &held.collect::<Vec<Val>>(), mine)
        };
        words.clone().map(word).collect()
    }

    fn is_bool(&self, ty: u32) -> bool {
        match self.spv.ty(ty) {
            Some(SpvType::Bool) => true,
            Some(SpvType::Vector { elem, .. }) => matches!(self.spv.ty(*elem), Some(SpvType::Bool)),
            _ => false,
        }
    }
}
