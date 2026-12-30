//! Transform feedback from the ngg program, by mesa's gfx12 design
//! (`ac_nir_ngg_build_streamout_buffer_info`, `ngg_nogs_build_streamout`).
//!
//! Each vertex's captured dwords are left in lds. Lanes 0 to 3 of
//! the subgroup's first wave then claim the subgroup's room in buffers 0 to
//! 3: an ordered add over the state block, which takes subgroups in the
//! order they were launched. Each such lane leaves in lds the offset its
//! buffer gives the subgroup and how many primitives fit there. Every
//! primitive lane below the least of those counts stores its vertices'
//! dwords to the buffers.

use alloc::vec::Vec;
use alloc::{format, vec};

use super::LowerCtx;
use super::vertex::{Interface, Launch};
use crate::ir::{Addr, Atomic, BinOp, BlockId, BufAtomic, CmpOp, Op, Term, Val, ValInfo};
use crate::record::{CompileError, XFB_BUFFERS};
use crate::spirv::{Decorations, SpvModule, SpvType};
use crate::spirv_defs as spv;

/// Bytes of lds before the vertices: each buffer's offset at `4b`, then the
/// primitives it lets the subgroup emit at `16 + 4b`.
pub(super) const SCRATCH: u32 = 32;
pub(super) const LDS_LIMIT: u32 = 65536;
/// The most vertices, and primitives, a subgroup holds.
pub(super) const SUBGROUP_LIMIT: u32 = 128;
/// The most vertices a primitive has.
const PRIM_VERTS: u32 = 3;

/// Byte offsets in the table (`XFB_TABLE_DWORDS`).
const TABLE_STATE: i32 = 64;
const TABLE_PRIM_VERTS: i32 = 72;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// Component `comp` of output variable `var`, its components in order.
    Var {
        var: u32,
        comp: u32,
    },
    Builtin {
        builtin: u32,
        comp: u32,
    },
}

/// A captured dword: it goes to `buffer` at `offset` bytes into a vertex.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Dword {
    pub buffer: usize,
    pub offset: u32,
    pub from: Source,
}

#[derive(Debug, Clone, Default)]
pub(super) struct Kept {
    pub stride: u32,
    /// Where in lds each is in the first vertex, and the output it holds.
    pub dwords: Vec<(u32, Source)>,
}

/// An odd count of dwords, so that lanes reading one dword of consecutive
/// vertices meet in no lds bank.
pub(super) fn stride(bytes: u32) -> u32 {
    bytes | 4
}

impl Kept {
    pub(super) fn packed(base: u32, from: impl IntoIterator<Item = Source>) -> Self {
        let at = (base..).step_by(4);
        let dwords: Vec<_> = at.zip(from).collect();
        Self {
            stride: stride(4 * dwords.len() as u32),
            dwords,
        }
    }

    pub(super) fn moved(&self, by: u32) -> Self {
        let mut to = self.clone();
        to.dwords.iter_mut().for_each(|d| d.0 += by);
        to
    }

    fn place(&self, from: Source) -> Result<i32, CompileError> {
        let found = self.dwords.iter().find(|d| d.1 == from);
        found
            .map(|d| d.0 as i32)
            .ok_or_else(|| CompileError::new("a captured dword is not kept"))
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Capture {
    /// By buffer, then offset.
    pub dwords: Vec<Dword>,
    /// Bytes a vertex takes in each buffer, 0 in a buffer nothing goes to.
    pub strides: [u32; XFB_BUFFERS],
}

impl Capture {
    /// What the outputs `referenced` by entry point `entry` capture. An
    /// output is captured when it, or its block's member, has an `Offset`;
    /// and only with the entry point's `Xfb` execution mode.
    pub(super) fn parse(
        spv: &SpvModule,
        entry: u32,
        referenced: &[bool],
    ) -> Result<Self, CompileError> {
        let mut cap = Self::default();
        if spv.exec_mode(entry, spv::EXEC_MODE_XFB).is_none() {
            return Ok(cap);
        }
        for gvar in spv.globals.iter().flatten() {
            if gvar.storage != spv::STORAGE_OUTPUT || !referenced[gvar.id as usize] {
                continue;
            }
            let Some(&SpvType::Pointer { pointee, .. }) = spv.ty(gvar.ptr_ty) else {
                continue;
            };
            let dec = spv.decoration(gvar.id);
            // An array of blocks is captured by as many buffers, one after another.
            let (block, count) = match spv.ty(pointee) {
                Some(&SpvType::Array { elem, len_const })
                    if matches!(spv.ty(elem), Some(SpvType::Struct { .. })) =>
                {
                    (elem, spv.const_u32(len_const).unwrap_or(0))
                }
                _ => (pointee, 1),
            };
            let mut first = 0;
            for buffer in 0..count {
                for Part { ty, dec: own } in parts(spv, gvar.id, block) {
                    let at = places(spv, ty)?;
                    let builtin = own.and_then(|d| d.builtin);
                    let from = |comp| source(gvar.id, builtin, first, comp);
                    cap.add(own, dec, buffer, &at, from)?;
                    first += at.len() as u32;
                }
            }
        }
        cap.check()?;
        cap.dwords.sort_by_key(|d| (d.buffer, d.offset));
        Ok(cap)
    }

    fn add(
        &mut self,
        own: Option<&Decorations>,
        outer: Option<&Decorations>,
        nth_block: u32,
        at: &[u32],
        from: impl Fn(u32) -> Source,
    ) -> Result<(), CompileError> {
        let Some(offset) = own.and_then(|d| d.offset) else {
            return Ok(());
        };
        let get = |f: fn(&Decorations) -> Option<u32>| own.and_then(f).or(outer.and_then(f));
        if let Some(stream) = get(|d| d.stream).filter(|&s| s != 0) {
            return Err(CompileError::new(format!(
                "transform feedback to stream {stream}: only stream 0 is supported"
            )));
        }
        let buffer = get(|d| d.xfb_buffer)
            .ok_or_else(|| CompileError::new("a captured output has no XfbBuffer"))?;
        let buffer = buffer.saturating_add(nth_block) as usize;
        if buffer >= XFB_BUFFERS {
            return Err(CompileError::new(format!(
                "transform feedback buffer {buffer} is past the last, {}",
                XFB_BUFFERS - 1
            )));
        }
        let stride = get(|d| d.xfb_stride).unwrap_or(0);
        let known = self.strides[buffer];
        if stride != 0 && known != 0 && stride != known {
            return Err(CompileError::new(format!(
                "transform feedback buffer {buffer} has strides {known} and {stride}"
            )));
        }
        if stride != 0 {
            self.strides[buffer] = stride;
        }
        for (comp, &at) in (0..).zip(at) {
            let offset = offset
                .checked_add(at)
                .ok_or_else(|| CompileError::new("a captured output lies past 4 GiB"))?;
            let from = from(comp);
            self.dwords.push(Dword {
                buffer,
                offset,
                from,
            });
        }
        Ok(())
    }

    fn check(&self) -> Result<(), CompileError> {
        for d in &self.dwords {
            let stride = self.strides[d.buffer];
            if stride == 0 || !stride.is_multiple_of(4) || !d.offset.is_multiple_of(4) {
                return Err(CompileError::new(format!(
                    "transform feedback buffer {} has stride {stride} and a dword at {}",
                    d.buffer, d.offset
                )));
            }
        }
        if !self.dwords.is_empty() && self.subgroup_verts() < PRIM_VERTS {
            return Err(CompileError::new(format!(
                "a vertex captures {} dwords, more than lds holds for a primitive",
                self.dwords.len()
            )));
        }
        Ok(())
    }

    fn written(&self) -> impl Iterator<Item = usize> + '_ {
        (0..XFB_BUFFERS).filter(|&b| self.strides[b] != 0)
    }

    pub(super) fn kept(&self, base: u32) -> Kept {
        Kept::packed(base, self.dwords.iter().map(|d| d.from))
    }

    pub(super) fn clips(&self) -> usize {
        let clips = self.dwords.iter().filter_map(|d| match d.from {
            Source::Builtin {
                builtin: spv::BUILTIN_CLIPDISTANCE,
                comp,
            } => Some(comp as usize + 1),
            _ => None,
        });
        clips.max().unwrap_or(0)
    }

    pub(super) fn subgroup_verts(&self) -> u32 {
        if self.dwords.is_empty() {
            return SUBGROUP_LIMIT;
        }
        ((LDS_LIMIT - SCRATCH) / self.kept(0).stride).min(SUBGROUP_LIMIT)
    }

    pub(super) fn lds_bytes(&self) -> u32 {
        if self.dwords.is_empty() {
            return 0;
        }
        SCRATCH + self.subgroup_verts() * self.kept(0).stride
    }
}

pub(super) struct Part<'a> {
    pub ty: u32,
    pub dec: Option<&'a Decorations>,
}

pub(super) fn parts(spv: &SpvModule, gid: u32, ty: u32) -> Vec<Part<'_>> {
    let Some(SpvType::Struct { fields }) = spv.ty(ty) else {
        let dec = spv.decoration(gid);
        return vec![Part { ty, dec }];
    };
    let member = |(i, &field)| Part {
        ty: field,
        dec: spv.member_decorations.get(&(ty, i)),
    };
    (0..).zip(fields).map(member).collect()
}

/// Each dword's bytes from the first. What holds a double is aligned to 8.
fn places(spv: &SpvModule, ty: u32) -> Result<Vec<u32>, CompileError> {
    fn walk(spv: &SpvModule, ty: u32, end: &mut u32, out: &mut Vec<u32>) {
        let to = if doubles(spv, ty) { 8 } else { 4 };
        *end = end.next_multiple_of(to);
        match spv.ty(ty) {
            Some(SpvType::Struct { fields }) => {
                fields.iter().for_each(|&field| walk(spv, field, end, out));
            }
            Some(&SpvType::Array { elem, len_const }) => {
                let len = spv.const_u32(len_const).unwrap_or(0);
                (0..len).for_each(|_| walk(spv, elem, end, out));
            }
            _ => {
                let dwords = spv.components(ty).unwrap_or(0) as u32;
                out.extend((0..dwords).map(|k| *end + 4 * k));
                *end += 4 * dwords;
            }
        }
        *end = end.next_multiple_of(to);
    }
    let mut out = Vec::with_capacity(spv.components(ty)?);
    walk(spv, ty, &mut 0, &mut out);
    Ok(out)
}

fn doubles(spv: &SpvModule, ty: u32) -> bool {
    match spv.ty(ty) {
        Some(SpvType::Struct { fields }) => fields.iter().any(|&field| doubles(spv, field)),
        Some(
            &(SpvType::Array { elem, .. }
            | SpvType::Vector { elem, .. }
            | SpvType::Matrix { column: elem, .. }),
        ) => doubles(spv, elem),
        Some(SpvType::Int { bits, .. } | SpvType::Float { bits, .. }) => *bits == 64,
        _ => false,
    }
}

/// Component `comp` of a built-in, or of what lies `first` components into
/// variable `var`.
fn source(var: u32, builtin: Option<u32>, first: u32, comp: u32) -> Source {
    match builtin {
        Some(builtin) => Source::Builtin { builtin, comp },
        None => Source::Var {
            var,
            comp: first + comp,
        },
    }
}

/// What the capture reads, loaded at the shader's entry.
pub(super) struct Feed {
    /// Each written buffer's descriptor.
    descs: [Option<Val>; XFB_BUFFERS],
    state: Val,
    prim_verts: Val,
    ordered_id: Val,
    pub prims: Val,
    pub tid: Val,
    /// The lane's primitive's among those given; past them all if it has none.
    pub place: Val,
    kept: Kept,
}

/// Where a buffer's written end lies in the state block, past the four
/// `{ ordered id, claimed bytes }` pairs.
const STATE_ENDS: i32 = 32;
/// Past the ends: the primitives written, then those there were to write.
const STATE_COUNTS: i32 = 48;

struct Settle {
    blk: BlockId,
    emit: Val,
    past: Val,
    offsets: Val,
}

/// The blocks of the first wave's claim, in the order they run.
struct Claim {
    setup: BlockId,
    retry: BlockId,
    claimed: BlockId,
}

impl LowerCtx<'_> {
    pub(super) fn load_feed(
        &mut self,
        blk: BlockId,
        cap: &Capture,
        face: &Interface,
        l: &Launch,
        kept: &Kept,
    ) -> Option<Feed> {
        let table = face.user_data.xfb?;
        let base = self.func.emit(
            blk,
            ValInfo::S2,
            Op::UserSgpr {
                idx: table,
                width: 2,
            },
        );
        let base = Addr::Scalar {
            base,
            soffset: None,
        };
        let mut load = |offset, width| self.func.load(blk, base.dwords(offset, width));
        let mut descs = [None; XFB_BUFFERS];
        for b in cap.written() {
            descs[b] = Some(load(16 * b as i32, 4));
        }
        let state = load(TABLE_STATE, 2);
        let prim_verts = load(TABLE_PRIM_VERTS, 1);
        let ordered_id = self.bits_of(blk, l.group, 0, 12);
        let prims = self.bits_of(blk, l.group, 22, 9);
        let tid = self.place_of(blk, l);
        Some(Feed {
            descs,
            state,
            prim_verts,
            ordered_id,
            prims,
            tid,
            place: tid,
            kept: kept.clone(),
        })
    }

    fn branch(&mut self, from: BlockId, term: Term) {
        self.leave(from, term);
        self.sealed.insert(from);
    }

    /// `vals` joined by `op`, one for each written buffer.
    fn join(
        &mut self,
        blk: BlockId,
        info: ValInfo,
        op: BinOp,
        vals: &[Val],
    ) -> Result<Val, CompileError> {
        let (&first, rest) = vals
            .split_first()
            .ok_or_else(|| CompileError::new("a capture writes no buffer"))?;
        Ok(rest
            .iter()
            .fold(first, |acc, &v| self.bin(blk, info, op, acc, v)))
    }

    /// A vector value holding `vals[b]` in lane `b` of each written buffer.
    fn per_buffer(&mut self, blk: BlockId, lane: Val, vals: &[(usize, Val)]) -> Val {
        let mut acc = self.emit_const_s(blk, 0);
        for &(b, v) in vals {
            let k = self.emit_const_s(blk, b as u32);
            let here = self
                .func
                .emit(blk, self.func.vcc(), Op::Cmp(CmpOp::EqU32, lane, k));
            acc = self.select(blk, ValInfo::V1, here, v, acc);
        }
        acc
    }

    /// The blocks that capture, run by every wave once its vertices are in
    /// lds; they go on to `next`. Returns the first.
    pub(super) fn capture(
        &mut self,
        cap: &Capture,
        feed: &Feed,
        l: &Launch,
        prim: Val,
        next: BlockId,
    ) -> Result<BlockId, CompileError> {
        // The card recovers a subgroup that hangs by its ordered id in s2,
        // which a capturing shader therefore never writes (radv's
        // `radv_aco_shader_info.h`).
        self.func.kept_sgprs |= 1 << 2;
        let [head, meet, setup, retry, claimed, share, settle, store] =
            core::array::from_fn(|_| self.func.new_block());
        let stores: [BlockId; PRIM_VERTS as usize] =
            core::array::from_fn(|_| self.func.new_block());
        let done = self.func.new_block();

        self.func.emit_void(head, Op::ExecSet(l.all));
        let mut bytes = Vec::new();
        for (b, desc) in feed.descs.iter().enumerate() {
            if let &Some(desc) = desc {
                let n = self.func.emit(head, ValInfo::S1, Op::Extract(desc, 2));
                bytes.push((b, n));
            }
        }
        let counts: Vec<Val> = bytes.iter().map(|&(_, n)| n).collect();
        let bound = self.join(head, ValInfo::S1, BinOp::Or, &counts)?;
        let zero = self.emit_const_s(head, 0);
        let live = self
            .func
            .emit(head, ValInfo::SCC, Op::Cmp(CmpOp::NeU32, bound, zero));
        let live = Term::CondBranchScc {
            cond: live,
            if_true: meet,
            if_false: next,
        };
        self.branch(head, live);

        // Every vertex is in lds before the first wave claims room for them.
        self.func.emit_void(meet, Op::Barrier { meet: true });
        let four = self.emit_const_s(meet, 4);
        self.only_below(meet, feed.tid, four);
        let to_claim = Term::CondBranchExecZ {
            if_zero: share,
            if_nonzero: setup,
        };
        self.branch(meet, to_claim);
        let claim = Claim {
            setup,
            retry,
            claimed,
        };
        self.claim(cap, feed, l.lane, &bytes, &claim, share)?;

        self.func.emit_void(share, Op::ExecSet(l.all));
        self.func.emit_void(share, Op::Barrier { meet: true });
        let at = self.emit_const_s(share, 0);
        let at = self.ensure_vgpr(share, at);
        let at = Addr::Shared { addr: at };
        let offsets = self.func.load(share, at.dwords(0, 4));
        let fits = self.func.load(share, at.dwords(16, 4));
        let mut each = Vec::new();
        for &(b, _) in &bytes {
            each.push(
                self.func
                    .emit(share, ValInfo::V1, Op::Extract(fits, b as u8)),
            );
        }
        // A buffer already past its end leaves -1: then nothing is written
        // and the subgroup is past (`vertexpostproc.adoc`: once a primitive
        // does not fit, the written count is no longer incremented).
        let least = self.join(share, ValInfo::V1, BinOp::MinI, &each)?;
        let zero = self.emit_const_s(share, 0);
        let emit = self.bin(share, ValInfo::V1, BinOp::MaxI, least, zero);
        let past = Op::Cmp(CmpOp::LtI32, least, zero);
        let past = self.func.emit(share, self.func.vcc(), past);
        let four = self.emit_const_s(share, 4);
        self.only_below(share, feed.tid, four);
        let to_settle = Term::CondBranchExecZ {
            if_zero: store,
            if_nonzero: settle,
        };
        self.branch(share, to_settle);
        let at = Settle {
            blk: settle,
            emit,
            past,
            offsets,
        };
        self.settle(cap, feed, l.lane, &bytes, &at)?;
        self.branch(settle, Term::Branch(store));

        self.func.emit_void(store, Op::ExecSet(l.all));
        self.only_below(store, feed.place, emit);
        let to_store = Term::CondBranchExecZ {
            if_zero: done,
            if_nonzero: stores[0],
        };
        self.branch(store, to_store);
        self.store_prims(cap, feed, prim, offsets, &stores, done)?;

        // The primitive is exported once its vertices are in memory.
        self.func.emit_void(done, Op::Barrier { meet: false });
        self.branch(done, Term::Branch(next));
        Ok(head)
    }

    /// Lane `b` of the first wave claims room in buffer `b`, of `bytes`, for
    /// the subgroup's primitives, and leaves in lds the offset it got and the
    /// primitives that fit there; then goes to `share`.
    fn claim(
        &mut self,
        cap: &Capture,
        feed: &Feed,
        lane: Val,
        bytes: &[(usize, Val)],
        c: &Claim,
        share: BlockId,
    ) -> Result<(), CompileError> {
        const V: ValInfo = ValInfo::V1;
        let setup = c.setup;
        let mut strides = Vec::new();
        for &(b, _) in bytes {
            let stride = self.emit_const_s(setup, cap.strides[b]);
            let mul = Op::Bin(BinOp::Mul, feed.prim_verts, stride);
            strides.push((b, self.func.emit(setup, ValInfo::S1, mul)));
        }
        let bytes = self.per_buffer(setup, lane, bytes);
        let stride = self.per_buffer(setup, lane, &strides);
        let zero = self.emit_const_s(setup, 0);
        let valid = self
            .func
            .emit(setup, self.func.vcc(), Op::Cmp(CmpOp::NeU32, bytes, zero));
        let all = self.bin(setup, V, BinOp::Mul, feed.prims, stride);
        let size = self.select(setup, V, valid, all, zero);
        let data = Op::Combine(vec![feed.ordered_id, size]);
        let data = self.func.emit(setup, ValInfo::V2, data);
        let three = self.emit_const_s(setup, 3);
        let voff = self.bin(setup, V, BinOp::Shl, lane, three);
        self.branch(setup, Term::Branch(c.retry));

        // Tried again until the subgroups launched before this one have
        // claimed theirs.
        let add = Op::GlobalAtomic {
            op: Atomic::OrderedAddB64,
            base: Some(feed.state),
            addr: voff,
            data,
            offset: 0,
        };
        let old = self.func.emit(c.retry, ValInfo::V2, add);
        let id = self.func.emit(c.retry, V, Op::Extract(old, 0));
        let ours = Op::Cmp(CmpOp::EqU32, id, feed.ordered_id);
        let ours = self.func.emit(c.retry, self.func.vcc(), ours);
        let ours = self.scc_cond(c.retry, ours)?;
        let again = Term::CondBranchScc {
            cond: ours,
            if_true: c.claimed,
            if_false: c.retry,
        };
        self.branch(c.retry, again);

        let at = c.claimed;
        let prev = self.func.emit(at, V, Op::Extract(old, 1));
        let offset = self.select(at, V, valid, prev, zero);
        let left = self.bin(at, V, BinOp::Sub, bytes, offset);
        let room = self.lower_bin_elem(at, spv::OPSDIV, left, stride)?;
        let over = Op::Cmp(CmpOp::GtU32, offset, bytes);
        let over = self.func.emit(at, self.func.vcc(), over);
        let most = self.bin(at, V, BinOp::MinI, feed.prims, room);
        let none = self.emit_const_s(at, u32::MAX);
        let fit = self.select(at, V, over, none, most);
        // An unbound buffer's outputs are dropped and limit no other.
        let fit = self.select(at, V, valid, fit, feed.prims);
        let two = self.emit_const_s(at, 2);
        let slot = self.bin(at, V, BinOp::Shl, lane, two);
        for (data, base) in [(offset, 0), (fit, 16)] {
            let to = Addr::Shared { addr: slot }.dwords(base, 1);
            self.func.store(at, to, data);
        }
        self.branch(at, Term::Branch(share));
        Ok(())
    }

    /// Lane `b` of the first wave settles buffer `b` once every lane's fit is
    /// known: a subgroup past the end gives back what it claimed, so the
    /// claims stay near the end; one that wrote raises the buffer's written
    /// end, which the driver hands to the counter. Lanes 0 and 1 count the
    /// primitives. None of it depends on the order the atomics land in.
    fn settle(
        &mut self,
        cap: &Capture,
        feed: &Feed,
        lane: Val,
        bytes: &[(usize, Val)],
        s: &Settle,
    ) -> Result<(), CompileError> {
        const V: ValInfo = ValInfo::V1;
        let blk = s.blk;
        let mut strides = Vec::new();
        let mut offsets = Vec::new();
        for &(b, _) in bytes {
            let stride = self.emit_const_s(blk, cap.strides[b]);
            let mul = Op::Bin(BinOp::Mul, feed.prim_verts, stride);
            strides.push((b, self.func.emit(blk, ValInfo::S1, mul)));
            let at = self.func.emit(blk, V, Op::Extract(s.offsets, b as u8));
            offsets.push((b, at));
        }
        let bytes = self.per_buffer(blk, lane, bytes);
        let stride = self.per_buffer(blk, lane, &strides);
        let offset = self.per_buffer(blk, lane, &offsets);
        let zero = self.emit_const_s(blk, 0);
        let valid = Op::Cmp(CmpOp::NeU32, bytes, zero);
        let valid = self.func.emit(blk, self.func.vcc(), valid);
        let claim = self.bin(blk, V, BinOp::Mul, feed.prims, stride);
        let claim = self.select(blk, V, valid, claim, zero);
        let back = self.bin(blk, V, BinOp::Sub, zero, claim);
        let back = self.select(blk, V, s.past, back, zero);
        let wrote = self.bin(blk, V, BinOp::Mul, s.emit, stride);
        let end = self.bin(blk, V, BinOp::Add, offset, wrote);
        let end = self.select(blk, V, s.past, zero, end);
        let end = self.select(blk, V, valid, end, zero);
        let three = self.emit_const_s(blk, 3);
        let pair = self.bin(blk, V, BinOp::Shl, lane, three);
        let two = self.emit_const_s(blk, 2);
        let word = self.bin(blk, V, BinOp::Shl, lane, two);
        let counts = self.per_buffer(blk, lane, &[(0, s.emit), (1, feed.prims)]);
        struct StateAtomicUpdate {
            op: BufAtomic,
            voff: Val,
            data: Val,
            offset: i32,
        }
        for update in [
            StateAtomicUpdate {
                op: BufAtomic::AddU32,
                voff: pair,
                data: back,
                offset: 4,
            },
            StateAtomicUpdate {
                op: BufAtomic::MaxU32,
                voff: word,
                data: end,
                offset: STATE_ENDS,
            },
            StateAtomicUpdate {
                op: BufAtomic::AddU32,
                voff: word,
                data: counts,
                offset: STATE_COUNTS,
            },
        ] {
            let op = Op::GlobalAtomic {
                op: Atomic::Dword(update.op),
                base: Some(feed.state),
                addr: update.voff,
                data: update.data,
                offset: update.offset,
            };
            self.func.emit_void(blk, op);
        }
        Ok(())
    }

    /// Each primitive lane stores its vertices' dwords: vertex `j` in
    /// `blocks[j]`, run when primitives have more than `j` vertices; then
    /// `done`.
    fn store_prims(
        &mut self,
        cap: &Capture,
        feed: &Feed,
        prim: Val,
        offsets: Val,
        blocks: &[BlockId],
        done: BlockId,
    ) -> Result<(), CompileError> {
        let first = blocks[0];
        let lead = self.bin(first, ValInfo::V1, BinOp::Mul, feed.place, feed.prim_verts);
        let mut bases = [None; XFB_BUFFERS];
        for b in cap.written() {
            let stride = self.emit_const_s(first, cap.strides[b]);
            let skip = self.bin(first, ValInfo::V1, BinOp::Mul, lead, stride);
            let at = self
                .func
                .emit(first, ValInfo::V1, Op::Extract(offsets, b as u8));
            bases[b] = Some(self.bin(first, ValInfo::V1, BinOp::Add, at, skip));
        }
        for (j, &blk) in blocks.iter().enumerate() {
            let vertex = Op::BfeU32 {
                src: prim,
                offset: 9 * j as u8,
                width: 8,
            };
            let vertex = self.func.emit(blk, ValInfo::V1, vertex);
            let at = self.shared_at(blk, vertex, feed.kept.stride);
            let mut vals = Vec::with_capacity(cap.dwords.len());
            for d in &cap.dwords {
                let from = at.dwords(feed.kept.place(d.from)?, 1);
                vals.push(self.func.load(blk, from));
            }
            for (d, data) in cap.dwords.iter().zip(vals) {
                let (Some(rsrc), Some(voff)) = (feed.descs[d.buffer], bases[d.buffer]) else {
                    return Err(CompileError::new("a captured dword's buffer is not loaded"));
                };
                let at = Addr::Buffer {
                    rsrc,
                    voff: Some(voff),
                };
                let offset = j as u32 * cap.strides[d.buffer] + d.offset;
                self.func.store(blk, at.dwords(offset as i32, 1), data);
            }
            let Some(&after) = blocks.get(j + 1) else {
                self.branch(blk, Term::Branch(done));
                break;
            };
            let k = self.emit_const_s(blk, j as u32 + 1);
            let more = Op::Cmp(CmpOp::GtU32, feed.prim_verts, k);
            let more = self.func.emit(blk, ValInfo::SCC, more);
            let more = Term::CondBranchScc {
                cond: more,
                if_true: after,
                if_false: done,
            };
            self.branch(blk, more);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloc::string::String;
    use alloc::vec::Vec;
    use alloc::{format, vec};

    use super::*;
    use crate::gfx12::rsrc_defs::SPI_SHADER_PGM_RSRC2_GS_LDS_SIZE;
    use crate::spec::Spec;
    use crate::tests::{compile_glsl_stage, disassemble_gfx12};
    use crate::{PipelineLayoutDesc, VertexShader, compile_vertex};

    const CAPTURES: &str = "#version 450
layout(location = 0) in vec4 inp;
layout(location = 0, xfb_buffer = 0, xfb_offset = 0, xfb_stride = 32) out vec4 a;
layout(location = 1) out vec2 b;
layout(xfb_buffer = 1, xfb_stride = 16) out gl_PerVertex {
    layout(xfb_offset = 0) vec4 gl_Position;
};
void main() { a = inp * 2.0; b = inp.yz; gl_Position = inp; }
";

    const PLAIN: &str = "#version 450
layout(location = 0) in vec4 inp;
layout(location = 0) out vec4 a;
layout(location = 1) out vec2 b;
void main() { a = inp * 2.0; b = inp.yz; gl_Position = inp; }
";

    fn vertex(spv: &[u32]) -> VertexShader {
        compile_vertex(
            spv,
            "main",
            &Spec::default(),
            &PipelineLayoutDesc::default(),
        )
        .unwrap()
    }

    fn parse(spv: &[u32]) -> (SpvModule, Capture) {
        let module = SpvModule::parse(spv, &Spec::default(), crate::WaveSize::W32).unwrap();
        let referenced = vec![true; module.id_count];
        let cap = Capture::parse(&module, module.entry_points[0].func_id, &referenced).unwrap();
        (module, cap)
    }

    fn lds_blocks(rsrc2: u32) -> u32 {
        let (shift, mask) = SPI_SHADER_PGM_RSRC2_GS_LDS_SIZE;
        (rsrc2 & mask) >> shift
    }

    /// The shader as if its entry point had no `Xfb` execution mode.
    fn without_xfb_mode(spv: &[u32]) -> Vec<u32> {
        let mut out = spv[..5].to_vec();
        let mut at = 5;
        while at < spv.len() {
            let n = (spv[at] >> 16) as usize;
            let op = (spv[at] & 0xffff) as u16;
            if op != spv::OPEXECUTIONMODE || spv[at + 2] != spv::EXEC_MODE_XFB {
                out.extend_from_slice(&spv[at..at + n]);
            }
            at += n;
        }
        out
    }

    #[test]
    fn an_output_with_an_offset_is_captured_a_dword_at_a_time() {
        let (module, cap) = parse(&compile_glsl_stage("vert", CAPTURES));
        let a = module
            .globals
            .iter()
            .flatten()
            .find(|g| {
                let dec = module.decoration(g.id);
                g.storage == spv::STORAGE_OUTPUT && dec.and_then(|d| d.location) == Some(0)
            })
            .unwrap()
            .id;
        let var = |comp| Source::Var { var: a, comp };
        let position = |comp| Source::Builtin {
            builtin: spv::BUILTIN_POSITION,
            comp,
        };
        let dword = |buffer, offset, from| Dword {
            buffer,
            offset,
            from,
        };
        let want: Vec<Dword> = (0..4)
            .map(|k| dword(0, 4 * k, var(k)))
            .chain((0..4).map(|k| dword(1, 4 * k, position(k))))
            .collect();
        assert_eq!(cap.dwords, want);
        assert_eq!(cap.strides, [32, 16, 0, 0]);
    }

    #[test]
    fn members_of_gl_per_vertex_are_captured_in_buffer_order() {
        let src = "#version 450
layout(location = 0) in vec4 inp;
layout(xfb_buffer = 2, xfb_stride = 28) out gl_PerVertex {
    layout(xfb_offset = 4) vec4 gl_Position;
    layout(xfb_offset = 0) float gl_PointSize;
    layout(xfb_offset = 20) float gl_ClipDistance[2];
};
void main() {
    gl_Position = inp;
    gl_PointSize = 2.0;
    gl_ClipDistance[0] = inp.x;
    gl_ClipDistance[1] = inp.y;
}
";
        let spv = compile_glsl_stage("vert", src);
        let (_, cap) = parse(&spv);
        let got: Vec<(u32, Source)> = cap.dwords.iter().map(|d| (d.offset, d.from)).collect();
        let builtin = |builtin, comp| Source::Builtin { builtin, comp };
        let want = vec![
            (0, builtin(spv::BUILTIN_POINTSIZE, 0)),
            (4, builtin(spv::BUILTIN_POSITION, 0)),
            (8, builtin(spv::BUILTIN_POSITION, 1)),
            (12, builtin(spv::BUILTIN_POSITION, 2)),
            (16, builtin(spv::BUILTIN_POSITION, 3)),
            (20, builtin(spv::BUILTIN_CLIPDISTANCE, 0)),
            (24, builtin(spv::BUILTIN_CLIPDISTANCE, 1)),
        ];
        assert_eq!(got, want);
        assert!(cap.dwords.iter().all(|d| d.buffer == 2));
        assert_eq!(cap.strides, [0, 0, 28, 0]);
        let vs = vertex(&spv);
        assert!(vs.user_data.xfb.is_some());
    }

    #[test]
    fn a_stream_other_than_the_first_is_refused() {
        let mut cap = Capture::default();
        let mut dec = Decorations {
            offset: Some(0),
            xfb_buffer: Some(0),
            xfb_stride: Some(4),
            stream: Some(0),
            ..Decorations::default()
        };
        let from = |comp| Source::Var { var: 1, comp };
        cap.add(Some(&dec), None, 0, &[0], from).unwrap();
        dec.stream = Some(1);
        let err = cap.add(Some(&dec), None, 0, &[0], from).unwrap_err();
        assert!(err.msg.contains("stream 1"), "{err}");
    }

    #[test]
    fn a_capturing_shader_takes_the_table_and_lds() {
        let vs = vertex(&compile_glsl_stage("vert", CAPTURES));
        let table = vs.user_data.xfb.unwrap();
        assert_eq!(table % 2, 0);
        assert_eq!(vs.user_data.count, table + 2);
        assert_eq!(vs.subgroup.verts_in, 128);
        // Nine dwords a vertex, the eight it captures and one for the banks,
        // past the 32 bytes of scratch: 4640 bytes, in 1 KiB.
        assert_eq!(lds_blocks(vs.rsrc[1]), 10);
    }

    #[test]
    fn a_vertex_that_captures_much_leaves_fewer_in_a_subgroup() {
        // glslang holds a buffer to 64 dwords a vertex.
        let outs: String = (0..31)
            .map(|l| {
                let (buffer, offset) = (l / 16, 16 * (l % 16));
                format!("layout(location = {l}, xfb_buffer = {buffer}, xfb_offset = {offset}) out vec4 o{l};\n")
            })
            .collect();
        let writes: String = (0..31).map(|l| format!("o{l} = inp * {l}.0;\n")).collect();
        let src = format!(
            "#version 450
layout(location = 0) in vec4 inp;
layout(xfb_buffer = 0, xfb_stride = 256) out;
layout(xfb_buffer = 1, xfb_stride = 240) out;
layout(xfb_buffer = 2, xfb_stride = 20) out;
{outs}
layout(xfb_buffer = 2) out gl_PerVertex {{
    layout(xfb_offset = 0) vec4 gl_Position;
    layout(xfb_offset = 16) float gl_PointSize;
}};
void main() {{
{writes}
gl_Position = inp;
gl_PointSize = 1.0;
}}
"
        );
        let vs = vertex(&compile_glsl_stage("vert", &src));
        // 129 dwords a vertex: 516 bytes, so 126 fit in what lds has past
        // the scratch.
        assert_eq!(vs.subgroup.verts_in, 126);
        assert_eq!(lds_blocks(vs.rsrc[1]), 128);
    }

    /// Each line of the shader's disassembly, with its byte address.
    fn lines(vs: &VertexShader) -> Vec<(u32, String)> {
        let dis = disassemble_gfx12(&vs.code[..vs.exec_size / 4]);
        dis.lines()
            .filter_map(|l| {
                let (inst, addr) = l.split_once("//")?;
                let addr = addr.trim().split(':').next()?;
                Some((
                    u32::from_str_radix(addr, 16).ok()?,
                    String::from(inst.trim()),
                ))
            })
            .collect()
    }

    fn branch_target(addr: u32, line: &str) -> Option<u32> {
        let imm: u16 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some(
            addr.wrapping_add(4)
                .wrapping_add_signed(4 * i32::from(imm as i16)),
        )
    }

    /// No instruction of a capturing shader writes s2, the subgroup's ordered
    /// id: none names it, or a range holding it, first, as a destination is
    /// named, but a compare, which only reads.
    #[test]
    fn a_capturing_shader_never_writes_its_ordered_id() {
        let vs = vertex(&compile_glsl_stage("vert", CAPTURES));
        let holds_s2 = |op: &str| {
            let op = op.trim_end_matches(',');
            let range = op.strip_prefix("s[").and_then(|r| r.strip_suffix(']'));
            let span = range.and_then(|r| r.split_once(':'));
            let span =
                span.and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
            op == "s2" || span.is_some_and(|(a, b)| (a..=b).contains(&2))
        };
        let writes: Vec<String> = lines(&vs)
            .into_iter()
            .map(|(_, l)| l)
            .filter(|l| {
                let mut words = l.split_whitespace();
                let op = words.next().unwrap_or("");
                let reads = op.starts_with("s_cmp") || op.starts_with("s_bitcmp");
                !reads && words.next().is_some_and(holds_s2)
            })
            .collect();
        assert_eq!(writes, Vec::<String>::new());
    }

    #[test]
    fn the_first_wave_claims_room_in_launch_order_and_every_wave_stores() {
        let vs = vertex(&compile_glsl_stage("vert", CAPTURES));
        let lines = lines(&vs);
        let at = |pat: &str| lines.iter().position(|(_, l)| l.starts_with(pat));
        let count = |pat: &str| lines.iter().filter(|(_, l)| l.starts_with(pat)).count();
        let barriers: Vec<usize> = (lines.iter().enumerate())
            .filter(|(_, (_, l))| l.starts_with("s_barrier_signal"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(barriers.len(), 2);

        let add = at("global_atomic_ordered_add_b64").unwrap();
        assert!(lines[add].1.ends_with("th:TH_ATOMIC_RETURN"));
        assert!(barriers[0] < add && add < barriers[1]);
        // The add is tried again from the branch that follows it.
        let (addr, branch) = lines[add..]
            .iter()
            .find(|(_, l)| l.starts_with("s_cbranch_scc0"))
            .unwrap();
        assert_eq!(branch_target(*addr, branch), Some(lines[add].0));

        // Once every fit is shared, a past subgroup's claim is given back
        // and the written end raised, before any primitive is stored.
        let give_back = at("global_atomic_add_u32").unwrap();
        assert!(lines[give_back].1.ends_with("offset:4"));
        let end = at("global_atomic_max_u32").unwrap();
        assert!(lines[end].1.ends_with("offset:32"));
        let first_store = at("buffer_store_b128").unwrap();
        assert!(barriers[1] < give_back && give_back < end && end < first_store);

        // Three vertices, each to both buffers, a vec4 to each.
        let stores = (lines.iter().enumerate())
            .filter(|(_, (_, l))| l.starts_with("buffer_store_b128"))
            .map(|(i, _)| i);
        let stores: Vec<usize> = stores.collect();
        assert_eq!(stores.len(), 6);
        assert!(stores.iter().all(|&s| s > barriers[1]));
        assert_eq!(count("ds_store_b128"), 2);
        assert_eq!(count("ds_store_b32"), 2);
        // A vertex's place in lds, where it is stored and for each vertex
        // of a primitive: nine dwords apart.
        let places = lines.iter().filter(|(_, l)| {
            (l.starts_with("v_mul_lo_u32")
                || l.starts_with("v_mul_u32_u24")
                || l.starts_with("v_mad_u32_u24"))
                && (l.ends_with(", 36") || l.contains(", 36,"))
        });
        assert_eq!(places.count(), 4);
        let prim = at("export prim").unwrap();
        let prim_check = lines[..prim]
            .iter()
            .rposition(|(_, l)| l.starts_with("s_mov_b32 exec_lo"));
        let back = lines
            .iter()
            .rev()
            .find(|(_, l)| l.starts_with("s_branch"))
            .unwrap();
        assert_eq!(
            branch_target(back.0, &back.1),
            prim_check.map(|p| lines[p].0)
        );
    }

    #[test]
    fn without_the_xfb_mode_nothing_is_captured() {
        let without = vertex(&without_xfb_mode(&compile_glsl_stage("vert", CAPTURES)));
        let plain = vertex(&compile_glsl_stage("vert", PLAIN));
        assert_eq!(without.user_data.xfb, None);
        assert_eq!(without.subgroup.verts_in, 128);
        assert_eq!(without, plain);
    }
}
