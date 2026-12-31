//! Executes one wave (32 or 64 lanes): registers, memory, and RDNA4 instruction semantics.
//!
//! Scalar and memory semantics are AMD's RDNA4 ISA pseudocode (tinygrad's
//! extraction of it) and its chapters on buffer addressing (§9.4, the V#
//! layout of §9.6) and LDS (§3.3.5.1); lane arithmetic lives in `valu`,
//! image descriptors, texels and filtering in `image`.

use alloc::rc::Rc;
use alloc::vec::Vec;
use alloc::{format, vec};
use core::cell::Cell;
use core::ops::Range;

use stel_compiler::WaveSize;
use stel_compiler::gfx12::decode::{
    self, DIM_2D, DIM_2D_ARRAY, DIM_2D_MSAA, DIM_2D_MSAA_ARRAY, DIM_3D, DIM_CUBE, Dst, EXEC_LO,
    Inst, M0, NULL, Op, Src, Unit, VCC_LO,
};

use crate::SimError;
use crate::image::{self, Ask, Filter, Level, Ssharp, Tsharp, Typed};
use crate::valu::{self, Fp, Row};

const LANES: usize = 64;
const TTMP0: u8 = 108;
const TTMP15: u8 = 123;
const SIGN: u32 = 0x8000_0000;

/// Float inline constants 240..=248 as f32 and f64 bits (§7.2, operand table).
const F32_INLINE: [u32; 9] = [
    0x3f00_0000,
    0xbf00_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x4000_0000,
    0xc000_0000,
    0x4080_0000,
    0xc080_0000,
    0x3e22_f983,
];
const F64_INLINE: [u64; 9] = [
    0x3fe0_0000_0000_0000,
    0xbfe0_0000_0000_0000,
    0x3ff0_0000_0000_0000,
    0xbff0_0000_0000_0000,
    0x4000_0000_0000_0000,
    0xc000_0000_0000_0000,
    0x4010_0000_0000_0000,
    0xc010_0000_0000_0000,
    0x3fc4_5f30_6dc9_c882,
];

/// Memory as a shader reaches it, by gpu address. An access that is not
/// wholly in mapped memory is a fault and moves nothing.
pub trait Space {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), SimError>;
    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), SimError>;
}

#[derive(Default)]
pub(crate) struct Memory {
    pub regions: Vec<(u64, Vec<u8>)>,
}

impl Memory {
    fn locate(&self, va: u64, n: usize) -> Result<(usize, usize), SimError> {
        self.regions
            .iter()
            .enumerate()
            .find_map(|(i, (base, bytes))| {
                let off = va.checked_sub(*base)? as usize;
                (off.checked_add(n)? <= bytes.len()).then_some((i, off))
            })
            .ok_or_else(|| SimError::Fault(format!("{n} bytes at unmapped va {va:#x}")))
    }
}

impl Space for Memory {
    fn read(&self, va: u64, out: &mut [u8]) -> Result<(), SimError> {
        let (r, off) = self.locate(va, out.len())?;
        out.copy_from_slice(&self.regions[r].1[off..off + out.len()]);
        Ok(())
    }

    fn write(&mut self, va: u64, data: &[u8]) -> Result<(), SimError> {
        let (r, off) = self.locate(va, data.len())?;
        self.regions[r].1[off..off + data.len()].copy_from_slice(data);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Code<'a> {
    Words(&'a [u32]),
    At(u64),
}

const CODE_STEP: usize = 256;
const LONGEST: usize = 8;

pub(crate) struct Program<'a> {
    code: Code<'a>,
    read: Vec<u32>,
    cache: Vec<Option<Inst>>,
    pub fp: Fp,
}

impl<'a> Program<'a> {
    pub(crate) fn new(code: Code<'a>, fp: Fp) -> Program<'a> {
        Program {
            code,
            read: Vec::new(),
            cache: Vec::new(),
            fp,
        }
    }

    fn fetch(&mut self, pc: usize, mem: &dyn Space) -> Result<&Inst, SimError> {
        if self.cache.len() <= pc {
            self.cache.resize(pc + 1, None);
        }
        match &mut self.cache[pc] {
            Some(i) => Ok(i),
            slot => Ok(slot.insert(decode_at(self.code, &mut self.read, pc, mem)?)),
        }
    }
}

fn decode_at(
    code: Code,
    read: &mut Vec<u32>,
    pc: usize,
    mem: &dyn Space,
) -> Result<Inst, SimError> {
    let code = match code {
        Code::Words(words) => words,
        Code::At(va) => {
            let mut step = [0u8; CODE_STEP];
            let mut word = [0u8; 4];
            while read.len() < pc + LONGEST {
                let at = va + 4 * read.len() as u64;
                let got = if mem.read(at, &mut step).is_ok() {
                    &step[..]
                } else if mem.read(at, &mut word).is_ok() {
                    &word[..]
                } else {
                    break;
                };
                let words = got.as_chunks::<4>().0;
                read.extend(words.iter().map(|w| u32::from_le_bytes(*w)));
            }
            read
        }
    };
    if pc >= code.len() {
        return Err(SimError::Decode(format!(
            "pc ran off the code to byte {:#x}",
            pc * 4
        )));
    }
    let i = decode::decode(code, pc).map_err(|e| SimError::Decode(e.0))?;
    check_supported(&i, pc)?;
    Ok(i)
}

fn check_supported(i: &Inst, pc: usize) -> Result<(), SimError> {
    if i.dpp && i.dpp_ctrl > 0xff {
        return Err(SimError::Unsupported(format!(
            "{} with dpp at byte {:#x}",
            i.op.name(),
            pc * 4
        )));
    }
    if i.unit == Unit::Buffer && i.mem.tfe {
        return Err(SimError::Unsupported(format!(
            "{} with tfe at byte {:#x}",
            i.op.name(),
            pc * 4
        )));
    }
    if i.unit == Unit::Image {
        let m = i.img;
        let checks = [
            ("tfe", m.tfe),
            ("lwe", m.lwe),
            ("unnormalized coordinates", m.unrm),
            ("r128", m.r128),
            ("d16", m.d16),
            ("a16", m.a16),
            ("dmask 0", m.dmask == 0),
            (
                "a dim other than 2d, 3d, cube, 2d array, 2d msaa or 2d msaa array",
                !matches!(
                    m.dim,
                    DIM_2D | DIM_3D | DIM_CUBE | DIM_2D_ARRAY | DIM_2D_MSAA | DIM_2D_MSAA_ARRAY
                ),
            ),
        ];
        if let Some((what, _)) = checks.into_iter().find(|x| x.1) {
            return Err(SimError::Unsupported(format!(
                "{} with {what} at byte {:#x}",
                i.op.name(),
                pc * 4
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
    Next,
    Signal,
    Wait,
    End,
    Jump(u64),
}

pub(crate) struct Env<'a> {
    pub mem: &'a mut dyn Space,
    pub lds: &'a mut [u8],
    pub approx: &'a mut Vec<&'static str>,
    /// A VALU instruction's three sources and its result, by lane.
    rows: [Row; 4],
}

impl<'a> Env<'a> {
    pub(crate) fn new(
        mem: &'a mut dyn Space,
        lds: &'a mut [u8],
        approx: &'a mut Vec<&'static str>,
    ) -> Env<'a> {
        let rows = [[0; LANES]; 4];
        Env {
            mem,
            lds,
            approx,
            rows,
        }
    }
}

/// A buffer resource (V#) as §9.6 lays it out.
struct Vsharp {
    base: u64,
    stride: u64,
    records: u64,
    oob: u32,
    unbound: bool,
    /// How many elements are interleaved, 16 bytes of each in turn.
    woven: Option<u64>,
}

impl Vsharp {
    fn parse(w: [u32; 4]) -> Result<Vsharp, SimError> {
        let scale = [1, 4, 8, 32][((w[3] >> 18) & 3) as usize];
        let swizzle = w[1] >> 30;
        let add_tid = (w[3] >> 23) & 1;
        let ty = w[3] >> 30;
        if swizzle & 1 != 0 && swizzle != 3 || add_tid != 0 || ty != 0 {
            return Err(SimError::Unsupported(format!(
                "V# {w:08x?}: swizzle {swizzle}, add_tid {add_tid}, type {ty}"
            )));
        }
        Ok(Vsharp {
            base: u64::from(w[0]) | (u64::from(w[1] & 0xffff) << 32),
            stride: u64::from((w[1] >> 16) & 0x3fff) * scale,
            records: u64::from(w[2]),
            oob: (w[3] >> 28) & 3,
            // §9.6 "Unbound Resources": data format 0 without add_tid.
            unbound: (w[3] >> 12) & 0x3f == 0,
            woven: (swizzle == 3).then(|| 8 << ((w[3] >> 21) & 3)),
        })
    }

    fn place(&self, idx: u64, off: u64) -> u64 {
        match self.woven {
            None => self.stride * idx + off,
            Some(n) => (idx / n) * self.stride * n + (off / 16 * n + idx % n) * 16 + off % 16,
        }
    }

    /// Table 56 for `bytes` at byte `off` of record `idx`; `soff` is the
    /// SGPR offset, which mode 3 takes out of num_records.
    fn out_of_bounds(&self, idx: u64, off: u64, soff: u64, bytes: u64) -> bool {
        let end = off + bytes;
        self.unbound
            || match self.oob {
                0 => idx >= self.records || end > self.stride,
                1 => idx >= self.records,
                2 => self.records == 0,
                _ => (self.stride * idx + end) as i64 > self.records as i64 - soff as i64,
            }
    }
}

/// What a register or memory holds before a shader writes it. Never zero and
/// never the same twice, so that reading it by mistake shows.
pub(crate) fn leftover(place: usize, lane: usize) -> u32 {
    let x = (place as u32) << 6 | lane as u32;
    let x = (x ^ 0x5eed_1e55).wrapping_mul(0x9e37_79b1);
    (x ^ x >> 15).wrapping_mul(0x85eb_ca77) | 1
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Sent {
    Export {
        lane: usize,
        target: u8,
        enabled: u8,
        done: bool,
        words: [u32; 4],
    },
    Message {
        which: u16,
        m0: u32,
    },
}

/// Each channel at the first corner, and the way from there to the second
/// and the third.
pub(crate) type Attribute = [[f32; 3]; 4];

/// The export targets of two blend sources.
pub(crate) const DUAL: [u8; 2] = [21, 22];

pub(crate) struct Wave {
    pub sent: Vec<Sent>,
    pub quads: Vec<Rc<[Attribute]>>,
    size: WaveSize,
    sgpr: [u32; 128],
    vgpr: Vec<u32>,
    sdef: u128,
    vdef: Vec<u64>,
    scratch: Vec<Vec<u8>>,
    scc: bool,
    scc_written: bool,
    pc: usize,
    pub steps: u64,
    /// The byte offset of the first instruction that read a register
    /// nothing wrote: hardware gives whatever the register last held.
    pub undefined: Cell<Option<usize>>,
}

/// The bytes of memory a dword of the instruction's data moves.
fn moved_bytes(op: Op) -> usize {
    match op.shape().mem {
        narrow @ (1 | 2) => usize::from(narrow),
        _ => 4,
    }
}

fn sext16(x: u16) -> u32 {
    x as i16 as i32 as u32
}

fn on(mut mask: u64) -> impl Iterator<Item = usize> {
    core::iter::from_fn(move || {
        let lane = mask.trailing_zeros() as usize;
        (mask != 0).then(|| {
            mask &= mask - 1;
            lane
        })
    })
}

impl Wave {
    pub(crate) fn new(size: WaveSize, vgprs: usize, scratch_en: bool) -> Wave {
        Wave {
            sent: Vec::new(),
            quads: Vec::new(),
            size,
            sgpr: core::array::from_fn(|r| {
                if r == usize::from(NULL) {
                    0
                } else {
                    leftover(r, 0)
                }
            }),
            vgpr: (0..vgprs)
                .flat_map(|r| (0..size.lanes()).map(move |lane| leftover(128 + r, lane as usize)))
                .collect(),
            sdef: 1 << NULL,
            vdef: vec![0; vgprs],
            scratch: vec![Vec::new(); if scratch_en { size.lanes() as usize } else { 0 }],
            scc: true,
            scc_written: true,
            pc: 0,
            steps: 0,
            undefined: Cell::new(None),
        }
    }

    pub(crate) fn restart(&mut self) {
        self.pc = 0;
    }

    pub(crate) fn set_sgpr(&mut self, code: u8, v: u32) {
        if let Some(s) = self.sgpr.get_mut(usize::from(code)) {
            *s = v;
            self.sdef |= 1 << code;
        }
    }

    fn lanes(&self) -> usize {
        self.size.lanes() as usize
    }

    pub(crate) fn set_vgpr(&mut self, r: usize, lane: usize, v: u32) {
        self.put_v(r, lane, v).unwrap_or(());
    }

    fn note_undefined(&self) {
        if self.undefined.get().is_none() {
            self.undefined.set(Some(self.pc * 4));
        }
    }

    fn s(&self, n: usize) -> u32 {
        if self.sdef >> n & 1 == 0 {
            self.note_undefined();
        }
        self.sgpr[n]
    }

    fn scc(&self) -> bool {
        if !self.scc_written {
            self.note_undefined();
        }
        self.scc
    }

    fn exec_words(&self, dwords: u8) -> u64 {
        let at = usize::from(EXEC_LO);
        let (lo, hi) = (u64::from(self.sgpr[at]), u64::from(self.sgpr[at + 1]));
        match dwords {
            2 => lo | hi << 32,
            _ => lo,
        }
    }

    pub(crate) fn set_exec(&mut self, dwords: u8, x: u64) {
        self.set_sgpr(EXEC_LO, x as u32);
        if dwords == 2 {
            self.set_sgpr(EXEC_LO + 1, (x >> 32) as u32);
        }
    }

    fn exec(&self) -> u64 {
        self.exec_words(self.size.mask_dwords())
    }

    #[inline]
    fn v(&self, r: usize, lane: usize) -> Result<u32, SimError> {
        Ok(self.row(r, 1 << lane)?[lane])
    }

    fn vgpr_range(&self, r: usize) -> SimError {
        SimError::Unsupported(format!(
            "v{r} beyond the {} allocated vgprs at byte {:#x}",
            self.vdef.len(),
            self.pc * 4
        ))
    }

    #[inline]
    fn put_v(&mut self, r: usize, lane: usize, x: u32) -> Result<(), SimError> {
        self.put_row(r, 1 << lane, 0, |_| x)
    }

    fn read(&self, s: Src, lane: usize) -> Result<u32, SimError> {
        Ok(match s {
            Src::Sgpr(NULL) => 0,
            Src::Sgpr(n) => self.s(usize::from(n)),
            Src::Vgpr(r) => self.v(usize::from(r), lane)?,
            Src::Inline(c @ 128..=192) => u32::from(c - 128),
            Src::Inline(c @ 193..=208) => (192 - i32::from(c)) as u32,
            Src::Inline(c) => F32_INLINE[usize::from(c.saturating_sub(240)).min(8)],
            Src::Lit(v) => v,
            Src::Scc => u32::from(self.scc()),
        })
    }

    fn moved(&self, s: Src, lane: usize) -> Result<(u32, bool), SimError> {
        let before = self.undefined.take();
        let x = self.read(s, lane)?;
        Ok((x, self.undefined.replace(before).is_none()))
    }

    fn read64(&self, s: Src) -> Result<u64, SimError> {
        Ok(match s {
            Src::Sgpr(NULL) => 0,
            Src::Sgpr(n) if n % 2 == 0 && n < 127 => {
                u64::from(self.s(usize::from(n))) | (u64::from(self.s(usize::from(n) + 1)) << 32)
            }
            Src::Inline(128..=208) => i64::from(self.read(s, 0)? as i32) as u64,
            Src::Inline(c) => F64_INLINE[usize::from(c.saturating_sub(240)).min(8)],
            Src::Scc => u64::from(self.scc()),
            _ => return Err(SimError::Unsupported(format!("64-bit source {s:?}"))),
        })
    }

    fn write_s(&mut self, d: Dst, x: u32) {
        if let Dst::Sgpr(n) = d
            && writable(n)
        {
            self.set_sgpr(n, x);
        }
    }

    fn scalar(&self, s: Src, dwords: u8) -> Result<u64, SimError> {
        match dwords {
            2 => self.read64(s),
            _ => Ok(u64::from(self.read(s, 0)?)),
        }
    }

    fn put_scalar(&mut self, d: Dst, dwords: u8, x: u64) -> Result<(), SimError> {
        match d {
            Dst::Sgpr(n) if dwords == 2 && writable(n) => {
                if n % 2 != 0 {
                    return Err(SimError::Unsupported(format!("64-bit destination {d:?}")));
                }
                self.set_sgpr(n, x as u32);
                self.write_s(Dst::Sgpr(n + 1), (x >> 32) as u32);
            }
            d => self.write_s(d, x as u32),
        }
        Ok(())
    }

    fn mask(&self, s: Src) -> Result<u64, SimError> {
        self.scalar(s, self.size.mask_dwords())
    }

    fn put_mask(&mut self, d: Dst, x: u64) -> Result<(), SimError> {
        self.put_scalar(d, self.size.mask_dwords(), x)
    }

    pub(crate) fn step(&mut self, prog: &mut Program, env: &mut Env) -> Result<Flow, SimError> {
        let (code, fp) = (prog.code, prog.fp);
        let i = prog.fetch(self.pc, &*env.mem)?;
        self.steps += 1;
        let next = self.pc + usize::from(i.words);
        if i.unit == Unit::Sopp {
            return self.sopp(i);
        }
        let undefined = self.undefined.take();
        let idle = self.exec() == 0;
        let flow = match i.unit {
            Unit::Salu if i.op == Op::SGetpcB64 => {
                let Code::At(va) = code else {
                    return Err(SimError::Unsupported(format!(
                        "s_getpc_b64 in code not in memory, at byte {:#x}",
                        self.pc * 4
                    )));
                };
                // The next instruction's address in 48 bits, unextended.
                let pc = (va + 4 * next as u64) & ((1 << 48) - 1);
                self.put_scalar(i.dst, 2, pc)?;
                Flow::Next
            }
            Unit::Salu if i.op == Op::SSetpcB64 => Flow::Jump(self.read64(i.src[0])?),
            Unit::Salu => self.salu(i)?,
            Unit::Smem => self.smem(i, env.mem).map(|_| Flow::Next)?,
            Unit::Valu => self.valu(i, fp, env).map(|_| Flow::Next)?,
            Unit::Buffer => self.buffer(i, env.mem).map(|_| Flow::Next)?,
            Unit::Lds if i.op == Op::DsBpermuteB32 => self.bpermute(i).map(|_| Flow::Next)?,
            Unit::Lds => self.lds(i, env.lds).map(|_| Flow::Next)?,
            Unit::Image => self.image(i, env).map(|_| Flow::Next)?,
            Unit::Global => self.global(i, env.mem).map(|_| Flow::Next)?,
            Unit::Scratch => self.scratch(i).map(|_| Flow::Next)?,
            Unit::Export => self.export(i).map(|_| Flow::Next)?,
            Unit::LdsDir if i.op == Op::DsParamLoad => self.param(i).map(|_| Flow::Next)?,
            Unit::Sopp | Unit::LdsDir => {
                return Err(SimError::Unsupported(format!(
                    "{} at byte {:#x}",
                    i.op.name(),
                    self.pc * 4
                )));
            }
        };
        let passes = match i.unit {
            Unit::Salu => idle || matches!(i.op, Op::SMovB32 | Op::SMovB64),
            Unit::Valu => idle,
            _ => false,
        };
        let unwritten = self.undefined.get().is_some();
        if unwritten && passes && i.op.exec_dwords() == 0 && self.forget(i) {
            self.undefined.set(None);
        }
        self.undefined.set(undefined.or(self.undefined.get()));
        self.pc = next;
        Ok(flow)
    }

    fn forget(&mut self, i: &Inst) -> bool {
        let moves = matches!(i.op, Op::SMovB32 | Op::SMovB64);
        self.scc_written &= i.unit != Unit::Salu || moves;
        let Dst::Sgpr(d) = i.dst else {
            return matches!(i.dst, Dst::Vgpr(_));
        };
        self.sdef &= !(((1 << i.op.dwords().0) - 1) << d);
        d < VCC_LO
    }

    fn param(&mut self, i: &Inst) -> Result<(), SimError> {
        let Dst::Vgpr(d) = i.dst else {
            return Ok(());
        };
        let (attr, chan) = (usize::from(i.ldsdir.attr), usize::from(i.ldsdir.chan));
        let live = wqm(self.exec());
        let mut row = [0; LANES];
        for lane in on(live).filter(|lane| lane % 4 < 3) {
            let of = self.quads.get(lane / 4).and_then(|q| q.get(attr));
            let of = of.ok_or_else(|| {
                SimError::Fault(format!("attribute {attr}, which the rasterizer has not"))
            })?;
            row[lane] = of[chan][lane % 4].to_bits();
        }
        self.put_row(usize::from(d), live, 0, |lane| row[lane])
    }

    /// `P10 * I + P0`, then `P20 * J` and that.
    fn interpolate(&mut self, i: &Inst) -> Result<(), SimError> {
        let (Dst::Vgpr(d), [Src::Vgpr(p), Src::Vgpr(by), Src::Vgpr(and)]) = (i.dst, i.src) else {
            return Err(SimError::Unsupported(
                "an interpolation of constants".into(),
            ));
        };
        let first = i.op == Op::VInterpP10F32;
        let exec = self.exec();
        let [p, by, and] = [p, by, and].map(usize::from);
        let mut out = [0; LANES];
        for lane in on(exec) {
            let quad = lane & !3;
            let f = |r: usize, lane: usize| self.v(r, lane).map(f32::from_bits);
            let slope = f(p, quad + if first { 1 } else { 2 })?;
            let rest = f(and, if first { quad } else { lane })?;
            out[lane] = crate::math::fma_f32(slope, f(by, lane)?, rest).to_bits();
        }
        self.put_row(usize::from(d), exec, 0, |lane| out[lane])
    }

    fn export(&mut self, i: &Inst) -> Result<(), SimError> {
        let exec = self.exec();
        // Two blend sources go by pairs of lanes, whole if either is on.
        let sent = match DUAL.contains(&i.exp.target) {
            true => exec | (exec & 0x5555_5555) << 1 | exec >> 1 & 0x5555_5555,
            false => exec,
        };
        for lane in on(sent) {
            let mut words = [0; 4];
            for (k, word) in words.iter_mut().enumerate() {
                if i.exp.en >> k & 1 != 0 {
                    *word = self.v(usize::from(i.exp.vsrc[k]), lane)?;
                }
            }
            self.sent.push(Sent::Export {
                lane,
                target: i.exp.target,
                enabled: i.exp.en,
                done: i.exp.done && exec >> lane & 1 != 0,
                words,
            });
        }
        Ok(())
    }

    fn sopp(&mut self, i: &Inst) -> Result<Flow, SimError> {
        let vcc = || self.mask(Src::Sgpr(VCC_LO));
        let taken = match i.op {
            Op::SBranch => true,
            Op::SCbranchScc0 => !self.scc(),
            Op::SCbranchScc1 => self.scc(),
            Op::SCbranchVccz => vcc()? == 0,
            Op::SCbranchVccnz => vcc()? != 0,
            Op::SCbranchExecz => self.exec() == 0,
            Op::SCbranchExecnz => self.exec() != 0,
            Op::SEndpgm => return Ok(Flow::End),
            Op::SBarrierWait if i.imm == 0xffff => {
                self.pc += 1;
                return Ok(Flow::Wait);
            }
            Op::SSendmsg => {
                let m0 = self.read(Src::Sgpr(M0), 0)?;
                self.sent.push(Sent::Message { which: i.imm, m0 });
                false
            }
            Op::SBarrierWait | Op::SCodeEnd => {
                return Err(SimError::Unsupported(format!(
                    "{} {:#x} at byte {:#x}",
                    i.op.name(),
                    i.imm,
                    self.pc * 4
                )));
            }
            _ => false,
        };
        let target = (self.pc as i64 + 1 + i64::from(i.imm as i16)) as usize;
        self.pc = if taken { target } else { self.pc + 1 };
        Ok(Flow::Next)
    }

    fn salu(&mut self, i: &Inst) -> Result<Flow, SimError> {
        if i.op == Op::SBarrierSignal {
            return match i.src[0] {
                Src::Inline(193) => Ok(Flow::Signal),
                s => Err(SimError::Unsupported(format!("s_barrier_signal {s:?}"))),
            };
        }
        // An SALU op that cannot write its destination changes nothing,
        // SCC included, except that SAVEEXEC and WREXEC still write EXEC
        // (§3.3.1.3, and NULL in the §7.2 operand table).
        if matches!(i.dst, Dst::Sgpr(n) if !writable(n)) && i.op.exec_dwords() == 0 {
            return Ok(Flow::Next);
        }
        let (to, from) = i.op.dwords();
        let (a, b) = (
            self.scalar(i.src[0], from[0])?,
            self.scalar(i.src[1], from[1])?,
        );
        let d = match i.dst {
            Dst::Sgpr(n) if matches!(i.op, Op::SAddkCoI32 | Op::SMulkI32) => self.s(usize::from(n)),
            _ => 0,
        };
        let (r, scc) = match self.salu_sized(i.op, a, b) {
            Some(out) => out,
            None => {
                let (r, scc) = self.salu_value(i, a as u32, b as u32, d)?;
                (r.map(u64::from), scc)
            }
        };
        if let Some(r) = r {
            self.put_scalar(i.dst, to, r)?;
        }
        self.scc = scc;
        self.scc_written |= !matches!(i.op, Op::SMovB32 | Op::SMovB64);
        Ok(Flow::Next)
    }

    fn salu_sized(&mut self, op: Op, a: u64, b: u64) -> Option<(Option<u64>, bool)> {
        let (to, from) = op.dwords();
        let (to, from) = (32 * u32::from(to), 32 * u32::from(from[0]));
        let scc = self.scc;
        let nz = |r: u64| {
            let r = r & (u64::MAX >> (64 - to));
            (Some(r), r != 0)
        };
        let count = u64::from(to - 1);
        Some(match op {
            Op::SMovB32 | Op::SMovB64 => (Some(a), scc),
            Op::SCselectB32 | Op::SCselectB64 => (Some(if self.scc() { a } else { b }), scc),
            Op::SNotB32 | Op::SNotB64 => nz(!a),
            Op::SBrevB32 => (Some(u64::from((a as u32).reverse_bits())), scc),
            Op::SWqmB32 | Op::SWqmB64 => nz(wqm(a)),
            Op::SAndB32 | Op::SAndB64 => nz(a & b),
            Op::SOrB32 | Op::SOrB64 => nz(a | b),
            Op::SXorB32 | Op::SXorB64 => nz(a ^ b),
            Op::SAndNot1B32 | Op::SAndNot1B64 => nz(a & !b),
            Op::SOrNot1B32 | Op::SOrNot1B64 => nz(a | !b),
            Op::SLshlB32 | Op::SLshlB64 => nz(a << (b & count)),
            Op::SLshrB32 | Op::SLshrB64 => nz(a >> (b & count)),
            Op::SBfmB64 => (Some(((1 << (a & count)) - 1) << (b & count)), scc),
            Op::SCtzI32B32 | Op::SCtzI32B64 | Op::SClzI32U32 | Op::SClzI32U64 if a == 0 => {
                (Some(u64::from(u32::MAX)), scc)
            }
            Op::SCtzI32B32 | Op::SCtzI32B64 => (Some(u64::from(a.trailing_zeros())), scc),
            Op::SClzI32U32 | Op::SClzI32U64 => {
                (Some(u64::from(a.leading_zeros() + from - 64)), scc)
            }
            Op::SBcnt1I32B32 | Op::SBcnt1I32B64 => nz(u64::from(a.count_ones())),
            Op::SCmpEqU64 => (None, a == b),
            Op::SCmpLgU64 => (None, a != b),
            op => {
                let words = op.exec_dwords();
                let e = self.exec_words(words);
                let (exec, kept) = match op {
                    Op::SAndSaveexecB32 | Op::SAndSaveexecB64 => (a & e, e),
                    Op::SOrSaveexecB32 | Op::SOrSaveexecB64 => (a | e, e),
                    Op::SXorSaveexecB32 | Op::SXorSaveexecB64 => (a ^ e, e),
                    Op::SAndNot1SaveexecB32 | Op::SAndNot1SaveexecB64 => (a & !e, e),
                    Op::SAndNot1WrexecB32 | Op::SAndNot1WrexecB64 => (a & !e, a & !e),
                    _ => return None,
                };
                self.set_exec(words, exec);
                (Some(kept), exec != 0)
            }
        })
    }

    fn salu_value(
        &self,
        i: &Inst,
        a: u32,
        b: u32,
        d: u32,
    ) -> Result<(Option<u32>, bool), SimError> {
        let scc = self.scc;
        let nz = |r: u32| (Some(r), r != 0);
        let (ai, bi) = (a as i32, b as i32);
        let k = sext16(i.imm);
        Ok(match i.op {
            Op::SAbsI32 => nz(ai.wrapping_abs() as u32),
            Op::SSextI32I16 => (Some(a as u16 as i16 as i32 as u32), scc),
            Op::SAddCoU32 => (Some(a.wrapping_add(b)), a.checked_add(b).is_none()),
            Op::SSubCoU32 => (Some(a.wrapping_sub(b)), b > a),
            Op::SAddCoI32 => (
                Some(ai.wrapping_add(bi) as u32),
                ai.checked_add(bi).is_none(),
            ),
            Op::SSubCoI32 => (
                Some(ai.wrapping_sub(bi) as u32),
                ai.checked_sub(bi).is_none(),
            ),
            Op::SAddCoCiU32 => {
                let t = u64::from(a) + u64::from(b) + u64::from(self.scc());
                (Some(t as u32), t >> 32 != 0)
            }
            Op::SSubCoCiU32 => {
                let t = a.wrapping_sub(b).wrapping_sub(u32::from(self.scc()));
                (Some(t), u64::from(b) + u64::from(scc) > u64::from(a))
            }
            Op::SMinI32 => (Some(if ai < bi { a } else { b }), ai < bi),
            Op::SMinU32 => (Some(a.min(b)), a < b),
            Op::SMaxI32 => (Some(if ai >= bi { a } else { b }), ai >= bi),
            Op::SMaxU32 => (Some(a.max(b)), a >= b),
            Op::SAshrI32 => nz((ai >> (b & 31)) as u32),
            Op::SBfeU32 | Op::SBfeI32 => nz(sbfe(i.op == Op::SBfeI32, a, b)),
            Op::SMulI32 => (Some(ai.wrapping_mul(bi) as u32), scc),
            Op::SMulHiU32 => (Some(((u64::from(a) * u64::from(b)) >> 32) as u32), scc),
            Op::SMulHiI32 => (Some(((i64::from(ai) * i64::from(bi)) >> 32) as u32), scc),
            Op::SMovkI32 => (Some(k), scc),
            Op::SAddkCoI32 => {
                let (di, ki) = (d as i32, k as i32);
                (
                    Some(di.wrapping_add(ki) as u32),
                    di.checked_add(ki).is_none(),
                )
            }
            Op::SMulkI32 => (Some((d as i32).wrapping_mul(k as i32) as u32), scc),
            op => match scmp(op, a, b) {
                Some(c) => (None, c),
                None => return Err(SimError::Unsupported(format!("{} on the SALU", op.name()))),
            },
        })
    }

    fn smem(&mut self, i: &Inst, mem: &dyn Space) -> Result<(), SimError> {
        let m = i.mem;
        let soff = u64::from(self.read(Src::Sgpr(m.soffset), 0)?);
        let bytes = moved_bytes(i.op);
        let align = u64::from((bytes as u32) - 1);
        let n = usize::from(i.op.shape().data);
        let Dst::Sgpr(d) = i.dst else {
            return Ok(());
        };
        if i.op.shape().ins[0] == 4 {
            let rsrc = Vsharp::parse(self.descriptor(m.base)?)?;
            let off = i64::from(m.offset as i32);
            if off < 0 {
                return Err(SimError::Unsupported(format!(
                    "negative s_buffer_load offset {off} at byte {:#x}",
                    self.pc * 4
                )));
            }
            let base_off = (off as u64).wrapping_add(soff) & !align;
            for k in 0..n {
                let at = base_off.wrapping_add(4 * k as u64);
                let mut w = [0u8; 4];
                // The card bounds a scalar load by whole dwords: a byte or a
                // half in the last, partial dword of the range reads as zero
                // (`dEQP-VK.ssbo.readonly.layout.*.int8_t`, RX 9070 XT,
                // 2026-12-15).
                if !rsrc.out_of_bounds(0, at & !3, 0, 4) {
                    mem.read(rsrc.base.wrapping_add(at), &mut w[..bytes])?;
                }
                let r = d.saturating_add(k as u8);
                if r < NULL {
                    self.write_s(Dst::Sgpr(r), u32::from_le_bytes(w));
                }
            }
            return Ok(());
        }
        let base = self.read64(Src::Sgpr(m.base))? & 0xffff_ffff_ffff;
        let va = base
            .wrapping_add(i64::from(m.offset as i32) as u64)
            .wrapping_add(soff)
            & !align;
        for k in 0..n {
            let mut w = [0u8; 4];
            mem.read(va.wrapping_add(4 * k as u64), &mut w[..bytes])?;
            let r = d.saturating_add(k as u8);
            if r < NULL {
                self.write_s(Dst::Sgpr(r), u32::from_le_bytes(w));
            }
        }
        Ok(())
    }

    /// Register `r` for every lane, noted undefined if a lane `exec` names
    /// was never written.
    fn row(&self, r: usize, exec: u64) -> Result<&[u32], SimError> {
        let def = self.vdef.get(r).ok_or_else(|| self.vgpr_range(r))?;
        if !def & exec != 0 {
            self.note_undefined();
        }
        let lanes = self.lanes();
        Ok(&self.vgpr[r * lanes..][..lanes])
    }

    fn lanes_of(&self, r: usize, exec: u64) -> Result<[u32; LANES], SimError> {
        let row = self.row(r, exec)?;
        let mut x = [0; LANES];
        x[..row.len()].copy_from_slice(row);
        Ok(x)
    }

    fn source(&self, i: &Inst, k: usize, exec: u64, v: &mut [u64]) -> Result<(), SimError> {
        let double = i.op.dwords().1[k] == 2;
        let sign = if double { 1 << 63 } else { u64::from(SIGN) };
        let abs = if i.abs >> k & 1 != 0 { sign } else { 0 };
        let neg = if i.neg >> k & 1 != 0 { sign } else { 0 };
        let mods = |x: u64| x & !abs ^ neg;
        let Src::Vgpr(r) = i.src[k] else {
            let x = if double {
                self.read64(i.src[k])?
            } else {
                u64::from(self.read(i.src[k], 0)?)
            };
            v.fill(mods(x));
            return Ok(());
        };
        let r = usize::from(r);
        let low = self.row(r, exec)?;
        let high = if double {
            self.row(r + 1, exec)?
        } else {
            &[0; LANES]
        };
        for ((v, &lo), &hi) in v.iter_mut().zip(low).zip(high) {
            *v = mods(u64::from(lo) | u64::from(hi) << 32);
        }
        Ok(())
    }

    /// Writes `x` into the bits of register `r` that `keep` leaves, in the
    /// lanes `exec` names.
    fn put_row(
        &mut self,
        r: usize,
        exec: u64,
        keep: u32,
        x: impl Fn(usize) -> u32,
    ) -> Result<(), SimError> {
        if r >= self.vdef.len() {
            return Err(self.vgpr_range(r));
        }
        self.vdef[r] |= exec;
        let lanes = self.lanes();
        let row = &mut self.vgpr[r * lanes..][..lanes];
        for lane in on(exec) {
            row[lane] = row[lane] & keep | x(lane) & !keep;
        }
        Ok(())
    }

    fn dot4(&mut self, i: &Inst) -> Result<(), SimError> {
        let signed_sum = i.op == Op::VDot4I32Iu8;
        if i.abs != 0 || i.omod != 0 || i.neg >> 2 != 0 || (!signed_sum && i.neg != 0) {
            return Err(SimError::Unsupported(format!(
                "{} with modifiers abs {} neg {} omod {} at byte {:#x}",
                i.op.name(),
                i.abs,
                i.neg,
                i.omod,
                self.pc * 4
            )));
        }
        let Dst::Vgpr(d) = i.dst else {
            return Err(SimError::Unsupported(
                "a dot without a vector destination".into(),
            ));
        };
        let byte = |x: u32, k: u32, signed: bool| {
            let b = (x >> (8 * k)) as u8;
            if signed {
                i64::from(b as i8)
            } else {
                i64::from(b)
            }
        };
        let exec = self.exec();
        for lane in on(exec) {
            let a = self.read(i.src[0], lane)?;
            let b = self.read(i.src[1], lane)?;
            let c = self.read(i.src[2], lane)?;
            let acc = if signed_sum {
                i64::from(c as i32)
            } else {
                i64::from(c)
            };
            let sum = (0..4).fold(acc, |t, k| {
                t + byte(a, k, i.neg & 1 != 0) * byte(b, k, i.neg & 2 != 0)
            });
            let r = match (i.clamp, signed_sum) {
                (false, _) => sum as u32,
                (true, true) => sum.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32 as u32,
                (true, false) => sum.clamp(0, i64::from(u32::MAX)) as u32,
            };
            self.put_v(usize::from(d), lane, r)?;
        }
        Ok(())
    }

    fn check_mods(&self, i: &Inst) -> Result<(), SimError> {
        let bad_in = (i.abs | i.neg) != 0 && !valu::float_sources(i.op);
        let bad_out = (i.omod != 0 || i.clamp) && !valu::float_result(i.op);
        if bad_in || bad_out || i.opsel != 0 {
            return Err(SimError::Unsupported(format!(
                "{} with modifiers abs {} neg {} omod {} clamp {} opsel {} at byte {:#x}",
                i.op.name(),
                i.abs,
                i.neg,
                i.omod,
                i.clamp,
                i.opsel,
                self.pc * 4
            )));
        }
        Ok(())
    }

    /// Bytes sum exactly, wrapping; `neg_lo` marks the signed byte matrices.
    /// Products of halves or fp8 are added in order, rounding each sum.
    /// The card's order and rounding are not known, so its last bits may differ.
    fn wmma(&mut self, i: &Inst) -> Result<(), SimError> {
        let iu8 = i.op == Op::VWmmaI3216x16x16Iu8;
        let fp8 = match i.op {
            Op::VWmmaF3216x16x16Fp8Fp8 => Some([false, false]),
            Op::VWmmaF3216x16x16Fp8Bf8 => Some([false, true]),
            Op::VWmmaF3216x16x16Bf8Fp8 => Some([true, false]),
            Op::VWmmaF3216x16x16Bf8Bf8 => Some([true, true]),
            _ => None,
        };
        let signs = if iu8 { 0b11 } else { 0 };
        let whole = self.exec() == u64::MAX >> (64 - self.lanes());
        let whole = whole && i.abs == 0 && i.neg & !signs == 0 && i.omod == 0 && !i.clamp;
        let bad = || {
            SimError::Unsupported(format!(
                "{} over part of a wave, with modifiers or on constants at byte {:#x}",
                i.op.name(),
                self.pc * 4
            ))
        };
        if !whole {
            return Err(bad());
        }
        let (Dst::Vgpr(d), [Src::Vgpr(a), Src::Vgpr(b), Src::Vgpr(c)]) = (i.dst, i.src) else {
            return Err(bad());
        };
        let bits = if iu8 || fp8.is_some() { 8 } else { 16 };
        let elem = |sim: &Self, r: u8, lane: usize, k: usize| {
            let x = sim.v(usize::from(r) + k * bits / 32, lane)?;
            Ok::<u32, SimError>((x >> (k * bits % 32)) & ((1 << bits) - 1))
        };
        let mut ma = [[0u32; 16]; 16];
        let mut mb = [[0u32; 16]; 16];
        let mut mc = [[0u32; 16]; 16];
        let per = self.size.matrix_elems();
        let place = |lane: usize| (lane % 16, (lane >> 1 & 8) + (lane >> 3 & 4));
        for lane in 0..self.lanes() {
            let (line, base) = place(lane);
            for k in 0..per {
                ma[line][base + k] = elem(self, a, lane, k)?;
                mb[base + k][line] = elem(self, b, lane, k)?;
                mc[base + k][line] = self.v(usize::from(c) + k, lane)?;
            }
        }
        let byte = |x: u32, which: u8| match i.neg >> which & 1 {
            1 => i32::from(x as u8 as i8),
            _ => x as i32,
        };
        let half = |x: u32| crate::math::f32_of_f16(x as u16);
        let f8 = |x: u32, bf8: bool| match bf8 {
            true => crate::math::f32_of_bf8(x as u8),
            false => crate::math::f32_of_fp8(x as u8),
        };
        for lane in 0..self.lanes() {
            let (col, base) = place(lane);
            for k in 0..per {
                let row = base + k;
                let (ar, acc) = (&ma[row], mc[row][col]);
                let sum = if iu8 {
                    let term = |j: usize| byte(ar[j], 0).wrapping_mul(byte(mb[j][col], 1));
                    (0..16).fold(acc as i32, |t, j| t.wrapping_add(term(j))) as u32
                } else if let Some([a_bf8, b_bf8]) = fp8 {
                    let term = |j: usize| f8(ar[j], a_bf8) * f8(mb[j][col], b_bf8);
                    (0..16)
                        .fold(f32::from_bits(acc), |t, j| t + term(j))
                        .to_bits()
                } else {
                    let term = |j: usize| half(ar[j]) * half(mb[j][col]);
                    (0..16)
                        .fold(f32::from_bits(acc), |t, j| t + term(j))
                        .to_bits()
                };
                self.put_v(usize::from(d) + k, lane, sum)?;
            }
        }
        Ok(())
    }

    fn fma_mix(&mut self, i: &Inst, fp: Fp) -> Result<(), SimError> {
        let Dst::Vgpr(d) = i.dst else {
            return Err(SimError::Unsupported(format!(
                "{} destination {:?} at byte {:#x}",
                i.op.name(),
                i.dst,
                self.pc * 4
            )));
        };
        let exec = self.exec();
        for lane in on(exec) {
            let s = [
                self.read(i.src[0], lane)?,
                self.read(i.src[1], lane)?,
                self.read(i.src[2], lane)?,
            ];
            let res = valu::fma_mix(s, i.opsel, i.abs, i.neg, i.clamp, fp);
            self.put_v(usize::from(d), lane, res)?;
        }
        Ok(())
    }

    fn valu_dual(
        &mut self,
        i: &Inst,
        y: decode::Dual,
        fp: Fp,
        env: &mut Env,
    ) -> Result<(), SimError> {
        let exec = self.exec();
        if exec == 0 {
            return Ok(());
        }
        let Dst::Vgpr(dx) = i.dst else {
            return Err(SimError::Decode("VOPD OPX has no vgpr dst".into()));
        };
        let n = self.lanes();
        let mut eval_half = |op: Op, srcs: [Src; 3]| -> Result<[u64; LANES], SimError> {
            let [a, b, c, wide] = &mut env.rows;
            for (src, row) in srcs.into_iter().zip([&mut *a, b, c]) {
                match src {
                    Src::Vgpr(r) => {
                        for (dst, &v) in row[..n].iter_mut().zip(self.row(usize::from(r), exec)?) {
                            *dst = u64::from(v);
                        }
                    }
                    s => row[..n].fill(u64::from(self.read(s, 0)?)),
                }
            }
            valu::eval(op, [a, b, c], n, fp, wide)?;
            Ok(*wide)
        };
        let rx = eval_half(i.op, i.src)?;
        let ry = eval_half(y.op, y.src)?;
        self.put_row(usize::from(dx), exec, 0, |l| rx[l] as u32)?;
        self.put_row(usize::from(y.dst), exec, 0, |l| ry[l] as u32)
    }

    fn valu(&mut self, i: &Inst, fp: Fp, env: &mut Env) -> Result<(), SimError> {
        if let Some(y) = i.dual {
            return self.valu_dual(i, y, fp, env);
        }
        if let Op::VDot4I32Iu8 | Op::VDot4U32U8 = i.op {
            return self.dot4(i);
        }
        if i.op.is(stel_compiler::gfx12::isa_defs::MATRIX) {
            return self.wmma(i);
        }
        if i.op == Op::VFmaMixF32 {
            return self.fma_mix(i, fp);
        }
        if matches!(i.op, Op::VInterpP10F32 | Op::VInterpP2F32) {
            return self.interpolate(i);
        }
        self.check_mods(i)?;
        let exec = self.exec();
        if i.op == Op::VNop {
            return Ok(());
        }
        // A lane write ignores `exec`.
        if let (Op::VWritelaneB32, Dst::Vgpr(d)) = (i.op, i.dst) {
            let (to, chosen) = self.moved(i.src[1], 0)?;
            let (x, written) = self.moved(i.src[0], 0)?;
            let lane = to as usize % self.lanes();
            self.put_v(usize::from(d), lane, x)?;
            if !chosen && exec != 0 {
                self.note_undefined();
            }
            self.vdef[usize::from(d)] &= match (chosen, written) {
                (true, true) => u64::MAX,
                (true, false) => !(1 << lane),
                (false, _) => 0,
            };
            return Ok(());
        }
        if i.op == Op::VSwapB32
            && let (Dst::Vgpr(d), Src::Vgpr(s)) = (i.dst, i.src[0])
        {
            for l in 0..self.lanes() {
                if (exec >> l) & 1 != 0 {
                    let a = self.read(Src::Vgpr(d), l)?;
                    let b = self.read(Src::Vgpr(s), l)?;
                    self.put_v(usize::from(d), l, b)?;
                    self.put_v(usize::from(s), l, a)?;
                }
            }
            return Ok(());
        }
        // Lane reads ignore `exec` but for which lane comes first.
        let one = match i.op {
            Op::VReadfirstlaneB32 if exec == 0 => Some(0),
            Op::VReadfirstlaneB32 => Some(exec.trailing_zeros() as usize),
            Op::VReadlaneB32 => Some(self.read(i.src[1], 0)? as usize % self.lanes()),
            _ => None,
        };
        if let Some(lane) = one {
            let (x, written) = self.moved(i.src[0], lane)?;
            self.write_s(i.dst, x);
            if !written && !self.forget(i) {
                self.note_undefined();
            }
            return Ok(());
        }
        if i.op.is(decode::TRANS) && exec != 0 && !env.approx.contains(&i.op.name()) {
            env.approx.push(i.op.name());
        }
        let picks = match i.op.is(decode::MASK) {
            true => Some(self.mask(i.src[2])?),
            false => None,
        };
        if exec == 0 {
            // Inactive lanes write 0 into a compare or carry mask (§7.2.3).
            return self.put_mask(i.sdst, 0);
        }
        let n = self.lanes();
        let [a, b, c, wide] = &mut env.rows;
        for (k, s) in [&mut *a, b, c].into_iter().enumerate() {
            match (k, picks) {
                (2, Some(picks)) => *s = core::array::from_fn(|l| picks >> l & 1),
                (0, _) if i.dpp => {
                    self.source(i, k, wqm(exec), &mut s[..n])?;
                    let of = *s;
                    let from = |l: usize| usize::from(i.dpp_ctrl >> (2 * (l % 4)) & 3);
                    *s = core::array::from_fn(|l| of[l & !3 | from(l)]);
                }
                _ => self.source(i, k, exec, &mut s[..n])?,
            }
        }
        let mask = valu::eval(i.op, [a, b, c], n, fp, wide)?;
        // check_mods leaves omod and clamp to f32 results.
        if i.omod != 0 || i.clamp {
            let mods = |x: u64| u64::from(valu::out_mods(x as u32, i.omod, i.clamp));
            wide[..n].iter_mut().for_each(|x| *x = mods(*x));
        }
        if let Dst::Vgpr(d) = i.dst {
            let d = usize::from(d);
            self.put_row(d, exec, valu::kept(i.op), |lane| wide[lane] as u32)?;
            if i.op.dwords().0 == 2 {
                self.put_row(d + 1, exec, 0, |lane| (wide[lane] >> 32) as u32)?;
            }
        }
        self.put_mask(i.sdst, mask & exec)
    }

    /// The `N` dwords of a descriptor from SGPR `s`, which starts on a quad.
    fn descriptor<const N: usize>(&self, s: u8) -> Result<[u32; N], SimError> {
        let b = usize::from(s);
        if b % 4 != 0 || b + N > usize::from(NULL) {
            return Err(SimError::Unsupported(format!(
                "a {N}-dword descriptor at s{b}"
            )));
        }
        Ok(core::array::from_fn(|k| self.s(b + k)))
    }

    fn buffer(&mut self, i: &Inst, mem: &mut dyn Space) -> Result<(), SimError> {
        let m = i.mem;
        let words = self.descriptor(m.base)?;
        let rsrc = Vsharp::parse(words)?;
        let soff = u64::from(self.read(Src::Sgpr(m.soffset), 0)?);
        if matches!(
            i.op,
            Op::BufferLoadFormatX
                | Op::BufferLoadFormatXy
                | Op::BufferLoadFormatXyz
                | Op::BufferLoadFormatXyzw
                | Op::BufferStoreFormatXyzw
        ) {
            return self.typed_buffer(i, &rsrc, words[3], soff, mem);
        }
        let store = matches!(
            i.op,
            Op::BufferStoreB32
                | Op::BufferStoreB64
                | Op::BufferStoreB96
                | Op::BufferStoreB128
                | Op::BufferStoreB8
                | Op::BufferStoreB16
        );
        let load = matches!(
            i.op,
            Op::BufferLoadB32
                | Op::BufferLoadB64
                | Op::BufferLoadB96
                | Op::BufferLoadB128
                | Op::BufferLoadU8
                | Op::BufferLoadU16
        );
        let bytes = moved_bytes(i.op);
        let (dwords, atomic) = (i.op.shape().data, i.op.is(decode::ATOMIC));
        if !(store || load || atomic) {
            return Err(SimError::Unsupported(format!(
                "{} at byte {:#x}",
                i.op.name(),
                self.pc * 4
            )));
        }
        let exec = self.exec();
        for lane in on(exec) {
            let va = usize::from(m.vaddr);
            let idx = if m.idxen { self.v(va, lane)? } else { 0 };
            let voff = if m.offen {
                self.v(va + usize::from(m.idxen), lane)?
            } else {
                0
            };
            if atomic {
                let off = u64::from(m.offset.wrapping_add(voff));
                let oob = rsrc.out_of_bounds(u64::from(idx), off, soff, 4);
                let addr = rsrc.base + soff + rsrc.place(idx.into(), off);
                self.atomic_at(i, m.data, (!oob).then_some(addr), lane, mem)?;
                continue;
            }
            for k in 0..usize::from(dwords) {
                let off = u64::from(m.offset.wrapping_add(voff).wrapping_add(4 * k as u32));
                let oob = rsrc.out_of_bounds(u64::from(idx), off, soff, bytes as u64);
                let addr = rsrc.base + soff + rsrc.place(idx.into(), off);
                let reg = usize::from(m.data) + k;
                if store {
                    let x = self.v(reg, lane)?;
                    if !oob {
                        mem.write(addr, &x.to_le_bytes()[..bytes])?;
                    }
                    continue;
                }
                let mut w = [0u8; 4];
                if !oob {
                    mem.read(addr, &mut w[..bytes])?;
                }
                self.put_v(reg, lane, u32::from_le_bytes(w))?;
            }
        }
        Ok(())
    }

    fn typed_buffer(
        &mut self,
        i: &Inst,
        rsrc: &Vsharp,
        word: u32,
        soff: u64,
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let m = i.mem;
        if m.offen || !m.idxen {
            return Err(SimError::Unsupported("a typed access by offset".into()));
        }
        let stores = i.op == Op::BufferStoreFormatXyzw;
        let data = usize::from(m.data)..usize::from(m.data + i.op.shape().data);
        if rsrc.unbound {
            return match stores {
                true => Ok(()),
                false => self.read_nothing(data),
            };
        }
        let typed = Typed::parse(word)?;
        let bytes = typed.format.bytes();
        let off = u64::from(m.offset);
        for lane in on(self.exec()) {
            let idx = u64::from(self.v(usize::from(m.vaddr), lane)?);
            let addr = rsrc.base + soff + rsrc.place(idx, off);
            let within = !rsrc.out_of_bounds(idx, off, soff, bytes as u64);
            // The card never answers a load that is not, as seen on navi 48.
            if within && !addr.is_multiple_of(bytes.min(4) as u64) {
                let what = format!("a typed access of {bytes} bytes at {addr:#x}");
                return Err(SimError::Fault(what));
            }
            let mut element = [0u8; 16];
            let element = &mut element[..bytes];
            if stores {
                let mut c = [0; 4];
                for (c, reg) in c.iter_mut().zip(data.clone()) {
                    *c = self.v(reg, lane)?;
                }
                typed.store(c, element);
                if within {
                    mem.write(addr, element)?;
                }
                continue;
            }
            if within {
                mem.read(addr, element)?;
            }
            for (c, reg) in typed.load(element).into_iter().zip(data.clone()) {
                self.put_v(reg, lane, c)?;
            }
        }
        Ok(())
    }

    fn atomic_at(
        &mut self,
        i: &Inst,
        reg: u8,
        addr: Option<u64>,
        lane: usize,
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let reg = usize::from(reg);
        let Some(addr) = addr else {
            if i.dst != Dst::None {
                self.put_v(reg, lane, 0)?;
            }
            return Ok(());
        };
        let mut w = [0u8; 4];
        mem.read(addr, &mut w)?;
        let old = u32::from_le_bytes(w);
        let val = self.v(reg, lane)?;
        let cmp = match i.op {
            Op::BufferAtomicCmpswapB32 | Op::ImageAtomicCmpswap => self.v(reg + 1, lane)?,
            _ => old,
        };
        if old == cmp {
            mem.write(addr, &atomic(i.op, old, val).to_le_bytes())?;
        }
        if i.dst != Dst::None {
            self.put_v(reg, lane, old)?;
        }
        Ok(())
    }

    fn global(&mut self, i: &Inst, mem: &mut dyn Space) -> Result<(), SimError> {
        let is_store = i.op.is(decode::STORE);
        let is_atomic = i.op.is(decode::ATOMIC);
        let ordered = i.op == Op::GlobalAtomicOrderedAddB64;
        if is_atomic && i.op.shape().mem != 4 && !ordered {
            return Err(SimError::Unsupported(format!(
                "{} at byte {:#x}",
                i.op.name(),
                self.pc * 4
            )));
        }
        let m = i.mem;
        let exec = self.exec();
        let n = usize::from(i.op.shape().data);
        let bytes = moved_bytes(i.op);
        for lane in on(exec) {
            let va = usize::from(m.vaddr);
            let base = if m.base != NULL {
                (self.read64(Src::Sgpr(m.base))? & 0xffff_ffff_ffff)
                    .wrapping_add(u64::from(self.v(va, lane)?))
            } else {
                u64::from(self.v(va, lane)?) | (u64::from(self.v(va + 1, lane)?) << 32)
            };
            let addr = base.wrapping_add(i64::from(m.offset as i32) as u64);
            if ordered {
                // Adds to the pair's value, and steps its id, on that id's turn.
                let mut pair = [0u8; 8];
                mem.read(addr, &mut pair)?;
                let old = u64::from_le_bytes(pair);
                let src = usize::from(m.data);
                let (id, more) = (self.v(src, lane)?, self.v(src + 1, lane)?);
                if old as u32 == id {
                    let value = ((old >> 32) as u32).wrapping_add(more);
                    let next = u64::from(value) << 32 | u64::from((id + 1) & 0xfff);
                    mem.write(addr, &next.to_le_bytes())?;
                }
                if let Dst::Vgpr(vdst) = i.dst {
                    self.put_v(usize::from(vdst), lane, old as u32)?;
                    self.put_v(usize::from(vdst) + 1, lane, (old >> 32) as u32)?;
                }
                continue;
            }
            if is_atomic {
                let src = usize::from(m.data);
                let mut w = [0u8; 4];
                mem.read(addr, &mut w)?;
                let old = u32::from_le_bytes(w);
                let cmp = match i.op {
                    Op::GlobalAtomicCmpswapB32 => self.v(src + 1, lane)?,
                    _ => old,
                };
                if old == cmp {
                    let new = atomic(i.op, old, self.v(src, lane)?);
                    mem.write(addr, &new.to_le_bytes())?;
                }
                if let Dst::Vgpr(vdst) = i.dst {
                    self.put_v(usize::from(vdst), lane, old)?;
                }
                continue;
            }
            for k in 0..n {
                let a = addr.wrapping_add(4 * k as u64);
                if is_store {
                    let x = self.v(usize::from(m.data) + k, lane)?;
                    mem.write(a, &x.to_le_bytes()[..bytes])?;
                } else if let Dst::Vgpr(vdst) = i.dst {
                    let mut w = [0u8; 4];
                    mem.read(a, &mut w[..bytes])?;
                    self.put_v(usize::from(vdst) + k, lane, u32::from_le_bytes(w))?;
                }
            }
        }
        Ok(())
    }

    fn scratch(&mut self, i: &Inst) -> Result<(), SimError> {
        const MAX_SCRATCH_PER_LANE: usize = 16 * 1024 * 1024;
        if self.scratch.is_empty() {
            return Err(SimError::Unsupported(format!(
                "{} without SCRATCH_EN at byte {:#x}",
                i.op.name(),
                self.pc * 4
            )));
        }
        let is_store = i.op.is(decode::STORE);
        let m = i.mem;
        let exec = self.exec();
        let n = usize::from(i.op.shape().data);
        let bytes = moved_bytes(i.op);
        let soff = if m.base != NULL {
            self.read(Src::Sgpr(m.base), 0)?
        } else {
            0
        };
        for lane in on(exec) {
            let voff = if m.offen {
                self.v(usize::from(m.vaddr), lane)?
            } else {
                0
            };
            let base = soff.wrapping_add(voff).wrapping_add(m.offset) as usize;
            let end = base.saturating_add(4 * n);
            if end > MAX_SCRATCH_PER_LANE {
                return Err(SimError::Unsupported(format!(
                    "{} offset {base:#x} exceeds simulator scratch cap",
                    i.op.name()
                )));
            }
            if self.scratch[lane].len() < end {
                let held = self.scratch[lane].len().div_ceil(4);
                let more = (held..end.div_ceil(4)).flat_map(|at| leftover(at, lane).to_le_bytes());
                self.scratch[lane].extend(more);
            }
            for k in 0..n {
                let a = base + 4 * k;
                if is_store {
                    let x = self.v(usize::from(m.data) + k, lane)?;
                    self.scratch[lane][a..a + bytes].copy_from_slice(&x.to_le_bytes()[..bytes]);
                } else if let Dst::Vgpr(vdst) = i.dst {
                    let mut w = [0u8; 4];
                    w[..bytes].copy_from_slice(&self.scratch[lane][a..a + bytes]);
                    self.put_v(usize::from(vdst) + k, lane, u32::from_le_bytes(w))?;
                }
            }
        }
        Ok(())
    }

    /// Image loads, stores and samples. The components DMASK enables sit in
    /// consecutive data VGPRs; a store writes 0 for those it leaves out
    /// (the ISA's description of DMASK).
    fn image(&mut self, i: &Inst, env: &mut Env) -> Result<(), SimError> {
        let g = i.img;
        if let Some(how) = Sampling::of(i.op) {
            return self.sampled(i, how, env);
        }
        let data = usize::from(g.data)..usize::from(g.data) + g.dmask.count_ones() as usize;
        let words = self.descriptor(g.rsrc)?;
        if words == [0; 8] && !decode::image_reads_data(i.op) {
            return self.read_nothing(data);
        }
        let t = Tsharp::parse(words)?;
        match i.op {
            Op::ImageLoad | Op::ImageLoadMip | Op::ImageStore | Op::ImageGetResinfo => {}
            op if op.is(decode::ATOMIC) => {}
            op => return Err(SimError::Unsupported(op.name().into())),
        }
        if decode::image_reads_data(i.op) {
            t.check_store()?;
        }
        let atomic = i.op.is(decode::ATOMIC);
        if atomic && t.texel_bytes() != 4 {
            let what = format!("{} on a texel that is no one dword", i.op.name());
            return Err(SimError::Unsupported(what));
        }
        let exec = self.exec();
        let coords = match g.dim {
            DIM_2D => 2,
            DIM_3D | DIM_CUBE | DIM_2D_ARRAY | DIM_2D_MSAA => 3,
            _ => 4,
        };
        let enabled = || (0..4).filter(move |c| g.dmask >> c & 1 != 0);
        let mut bytes = [0u8; 16];
        let bytes = &mut bytes[..t.texel_bytes()];
        for lane in on(exec) {
            if i.op == Op::ImageGetResinfo {
                let info = t.resinfo(self.v(usize::from(g.addr[0]), lane)?);
                for (k, ch) in enabled().enumerate() {
                    self.put_v(usize::from(g.data) + k, lane, info[ch])?;
                }
                continue;
            }
            let mut a = [0u32; 4];
            for (k, v) in a.iter_mut().enumerate().take(coords) {
                *v = self.v(usize::from(g.addr[k]), lane)?;
            }
            let (l, s) = match g.dim {
                DIM_2D_MSAA => (0, a[2]),
                DIM_2D_MSAA_ARRAY => (a[2], a[3]),
                _ => (a[2], 0),
            };
            let mip = match i.op {
                Op::ImageLoadMip => self.v(usize::from(g.addr[coords]), lane)?,
                _ => 0,
            };
            let at = t.texel_of(mip, [a[0], a[1], l], s)?;
            if i.op == Op::ImageStore {
                let mut c = [0u32; 4];
                for (k, ch) in enabled().enumerate() {
                    c[ch] = self.v(usize::from(g.data) + k, lane)?;
                }
                t.store(c, bytes);
                env.mem.write(at, bytes)?;
                continue;
            }
            if atomic {
                self.atomic_at(i, g.data, Some(at), lane, env.mem)?;
                continue;
            }
            env.mem.read(at, bytes)?;
            let c = t.load(bytes, a[0], a[1]);
            for (k, ch) in enabled().enumerate() {
                self.put_v(usize::from(g.data) + k, lane, c[ch])?;
            }
        }
        Ok(())
    }

    /// A descriptor of zeros reads as zeros.
    fn read_nothing(&mut self, mut data: Range<usize>) -> Result<(), SimError> {
        data.try_for_each(|reg| self.put_row(reg, self.exec(), 0, |_| 0))
    }

    /// The operands come in this order: offset, bias, reference, derivatives,
    /// coordinates, level. Past the fourth they follow it in one run.
    fn sampled(&mut self, i: &Inst, how: Sampling, env: &mut Env) -> Result<(), SimError> {
        let g = i.img;
        let words: [u32; 8] = self.descriptor(g.rsrc)?;
        let channels: Vec<usize> = match how.gather {
            true => (0..4).collect(),
            false => (0..4).filter(|c| g.dmask >> c & 1 != 0).collect(),
        };
        let first = usize::from(g.data);
        let exec = self.exec();
        if words == [0; 8] {
            return self.read_nothing(first..first + channels.len());
        }
        let t = Tsharp::parse(words)?;
        let samp = Ssharp::parse(self.descriptor(g.samp)?)?;
        let approx = [samp.min, samp.mag].contains(&Filter::Linear) && exec != 0;
        if approx && !env.approx.contains(&i.op.name()) {
            env.approx.push(i.op.name());
        }
        let axes = if g.dim == DIM_3D { 3 } else { 2 };
        let coords = if g.dim == DIM_2D { 2 } else { 3 };
        let reg = |k: usize| match k {
            0..=2 => usize::from(g.addr[k]),
            _ => usize::from(g.addr[3]) + k - 3,
        };
        let mut next = 0;
        let mut take = |n: usize| {
            next += n;
            next - n
        };
        let offset = how.offset.then(|| take(1));
        let bias = how.bias.then(|| take(1));
        let near = how.compare.then(|| take(1));
        let grads = (how.level == Asks::Grads).then(|| take(2 * axes));
        let at = take(coords);
        let lod = (how.level == Asks::Lod).then(|| take(1));
        // Every lane of a quad reads its first, which the result may be put over.
        let mut out = [[0u32; 4]; LANES];
        for lane in on(exec) {
            let f = |k: usize, lane: usize| self.v(reg(k), lane).map(f32::from_bits);
            let read = |first: usize, n: usize, lane: usize| {
                let mut out = [0f32; 3];
                for (k, o) in out.iter_mut().enumerate().take(n) {
                    *o = f(first + k, lane)?;
                }
                Ok::<_, SimError>(out)
            };
            let level = match (how.level, lod, grads) {
                (_, Some(k), _) => Level::At(f(k, lane)?),
                (_, _, Some(k)) => {
                    Level::Moves([read(k, axes, lane)?, read(k + axes, axes, lane)?])
                }
                (Asks::Auto | Asks::Which, ..) => {
                    let quad = lane & !3;
                    let n = if t.cube { coords } else { axes };
                    let own = read(at, coords, lane)?[2];
                    let corner = |l: usize| {
                        let c = read(at, n, quad + l)?;
                        Ok::<_, SimError>(if t.cube { image::refaced(c, own) } else { c })
                    };
                    let [o, x, y] = [corner(0)?, corner(1)?, corner(2)?];
                    let away = |a: [f32; 3]| core::array::from_fn(|k| a[k] - o[k]);
                    Level::Moves([away(x), away(y)])
                }
                _ => Level::At(0.0),
            };
            let offset = match offset {
                Some(k) => {
                    let packed = self.v(reg(k), lane)?;
                    [0, 8, 16].map(|s| ((packed >> s) as i32) << 26 >> 26)
                }
                None => [0; 3],
            };
            let ask = Ask {
                at: read(at, coords, lane)?,
                level,
                bias: bias.map_or(Ok(0.0), |k| f(k, lane))?,
                near: near.map(|k| f(k, lane)).transpose()?,
                offset,
                gather: how.gather.then(|| g.dmask.trailing_zeros() as usize),
            };
            out[lane] = match how.level {
                Asks::Which => {
                    let lods = image::lods(&t, &samp, &ask);
                    [lods.level.to_bits(), lods.asked.to_bits(), 0, 0]
                }
                _ => image::sample(&t, &samp, &ask, |va, b| env.mem.read(va, b))?,
            };
        }
        for (k, ch) in channels.into_iter().enumerate() {
            self.put_row(first + k, exec, 0, |lane| out[lane][ch])?;
        }
        Ok(())
    }

    /// Each lane takes `data` from the lane its address names in dwords,
    /// modulo the wave; a lane that is off gives 0 (RDNA4 ISA, DS_BPERMUTE_B32:
    /// EXEC applies to the reads as well as the writes). LDS is not touched.
    /// On gfx12, bpermute reaches across all 64 lanes (ACO `emit_bpermute`).
    fn bpermute(&mut self, i: &Inst) -> Result<(), SimError> {
        let (m, exec) = (i.mem, self.exec());
        let Dst::Vgpr(vdst) = i.dst else {
            return Ok(());
        };
        let mut got = [0; LANES];
        for lane in on(exec) {
            let addr = self.v(usize::from(m.base), lane)?.wrapping_add(m.offset);
            let from = (addr / 4) as usize % self.lanes();
            if exec >> from & 1 != 0 {
                got[lane] = self.v(usize::from(m.data), from)?;
            }
        }
        for lane in on(exec) {
            self.put_v(usize::from(vdst), lane, got[lane])?;
        }
        Ok(())
    }

    /// DS loads and stores; out-of-range LDS reads a value as 0 if any of
    /// its bytes is outside, and stores drop only the outside bytes
    /// (§3.3.5.1, unaligned mode, which SH_MEM_CONFIG selects).
    fn lds(&mut self, i: &Inst, lds: &mut [u8]) -> Result<(), SimError> {
        let m = i.mem;
        let store = matches!(
            i.op,
            Op::DsStoreB8
                | Op::DsStoreB16
                | Op::DsStoreB32
                | Op::DsStoreB64
                | Op::DsStoreB96
                | Op::DsStoreB128
        );
        let n = moved_bytes(i.op);
        let dwords = usize::from(i.op.shape().data);
        let exec = self.exec();
        let (Dst::Vgpr(vdst), true) = (i.dst, exec != 0) else {
            return Ok(());
        };
        let (vdst, data) = (usize::from(vdst), usize::from(m.data));
        let at = self.lanes_of(usize::from(m.base), exec)?;
        let at = at.map(|a| a.wrapping_add(m.offset) as usize);
        if i.op.is(decode::ATOMIC) {
            let val = self.lanes_of(data, exec)?;
            // gfx11 on: the value to store first, what to compare with second.
            let cmp = match i.op {
                Op::DsCmpstoreRtnB32 => Some(self.lanes_of(usize::from(m.data1), exec)?),
                _ => None,
            };
            let mut old = [0; LANES];
            for lane in on(exec) {
                let held = lds.get_mut(at[lane]..at[lane] + 4);
                old[lane] = held
                    .as_ref()
                    .map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                if let (true, Some(b)) = (cmp.is_none_or(|c| c[lane] == old[lane]), held) {
                    b.copy_from_slice(&atomic(i.op, old[lane], val[lane]).to_le_bytes());
                }
            }
            return self.put_row(vdst, exec, 0, |lane| old[lane]);
        }
        let mut x = [[0; LANES]; 4];
        if store {
            for (k, x) in x.iter_mut().enumerate().take(dwords) {
                *x = self.lanes_of(data + k, exec)?;
            }
            for lane in on(exec) {
                for (k, x) in x.iter().enumerate().take(dwords) {
                    let bytes = x[lane].to_le_bytes();
                    let to = lds.iter_mut().skip(at[lane] + 4 * k);
                    to.zip(&bytes[..n]).for_each(|(d, b)| *d = *b);
                }
            }
            return Ok(());
        }
        for lane in on(exec) {
            for (k, x) in x.iter_mut().enumerate().take(dwords) {
                let a = at[lane] + 4 * k;
                let mut w = [0; 4];
                if let Some(b) = lds.get(a..a + n) {
                    w[..n].copy_from_slice(b);
                }
                x[lane] = u32::from_le_bytes(w);
            }
        }
        for (k, x) in x.iter().enumerate().take(dwords) {
            self.put_row(vdst + k, exec, 0, |lane| x[lane])?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asks {
    Auto,
    First,
    Lod,
    Grads,
    Which,
}

#[derive(Clone, Copy)]
struct Sampling {
    level: Asks,
    offset: bool,
    bias: bool,
    compare: bool,
    gather: bool,
}

impl Sampling {
    fn of(op: Op) -> Option<Self> {
        let name = op.name();
        let gather = name.starts_with("image_gather4");
        let which = op == Op::ImageGetLod;
        if !name.starts_with("image_sample") && !gather && !which {
            return None;
        }
        let has = |part: &str| name.split('_').any(|p| p == part);
        Some(Self {
            level: match () {
                () if which => Asks::Which,
                () if has("lz") => Asks::First,
                () if has("l") => Asks::Lod,
                () if has("d") => Asks::Grads,
                () => Asks::Auto,
            },
            offset: has("o"),
            bias: has("b"),
            compare: has("c"),
            gather,
        })
    }
}

fn atomic(op: Op, old: u32, val: u32) -> u32 {
    match op {
        Op::BufferAtomicAddU32
        | Op::GlobalAtomicAddU32
        | Op::DsAddRtnU32
        | Op::ImageAtomicAddUint => old.wrapping_add(val),
        Op::BufferAtomicSubU32
        | Op::GlobalAtomicSubU32
        | Op::DsSubRtnU32
        | Op::ImageAtomicSubUint => old.wrapping_sub(val),
        Op::BufferAtomicMinI32
        | Op::GlobalAtomicMinI32
        | Op::DsMinRtnI32
        | Op::ImageAtomicMinInt => (old as i32).min(val as i32) as u32,
        Op::BufferAtomicMaxI32
        | Op::GlobalAtomicMaxI32
        | Op::DsMaxRtnI32
        | Op::ImageAtomicMaxInt => (old as i32).max(val as i32) as u32,
        Op::BufferAtomicMinU32
        | Op::GlobalAtomicMinU32
        | Op::DsMinRtnU32
        | Op::ImageAtomicMinUint => old.min(val),
        Op::BufferAtomicMaxU32
        | Op::GlobalAtomicMaxU32
        | Op::DsMaxRtnU32
        | Op::ImageAtomicMaxUint => old.max(val),
        Op::BufferAtomicAndB32 | Op::GlobalAtomicAndB32 | Op::DsAndRtnB32 | Op::ImageAtomicAnd => {
            old & val
        }
        Op::BufferAtomicOrB32 | Op::GlobalAtomicOrB32 | Op::DsOrRtnB32 | Op::ImageAtomicOr => {
            old | val
        }
        Op::BufferAtomicXorB32 | Op::GlobalAtomicXorB32 | Op::DsXorRtnB32 | Op::ImageAtomicXor => {
            old ^ val
        }
        _ => val,
    }
}

fn wqm(mask: u64) -> u64 {
    let quads = (mask | mask >> 1 | mask >> 2 | mask >> 3) & 0x1111_1111_1111_1111;
    quads * 0xf
}

/// Whether a shader may write SGPR code `n`: not NULL, and not a TTMP
/// outside the trap handler (§3.3.1.3).
fn writable(n: u8) -> bool {
    n != NULL && !(TTMP0..=TTMP15).contains(&n)
}

/// S_BFE_{U,I}32: offset S1[4:0], width S1[22:16].
fn sbfe(signed: bool, a: u32, b: u32) -> u32 {
    let (off, w) = (b & 31, (b >> 16) & 0x7f);
    let mask = if w >= 32 { u32::MAX } else { (1u32 << w) - 1 };
    let t = if signed {
        ((a as i32) >> off) as u32 & mask
    } else {
        (a >> off) & mask
    };
    match (signed, w) {
        (false, _) | (true, 32..) => t,
        (true, 0) => 0,
        (true, w) => ((t << (32 - w)) as i32 >> (32 - w)) as u32,
    }
}

fn scmp(op: decode::Op, a: u32, b: u32) -> Option<bool> {
    let (i, j) = (a as i32, b as i32);
    Some(match op {
        Op::SCmpEqI32 | Op::SCmpEqU32 => a == b,
        Op::SCmpLgI32 | Op::SCmpLgU32 => a != b,
        Op::SCmpGtI32 => i > j,
        Op::SCmpGeI32 => i >= j,
        Op::SCmpLtI32 => i < j,
        Op::SCmpLeI32 => i <= j,
        Op::SCmpGtU32 => a > b,
        Op::SCmpGeU32 => a >= b,
        Op::SCmpLtU32 => a < b,
        Op::SCmpLeU32 => a <= b,
        _ => return None,
    })
}

#[cfg(test)]
mod wave64;

#[cfg(test)]
pub(crate) mod tests {
    use alloc::string::String;
    use alloc::vec::Vec;
    use core::sync::atomic::{AtomicUsize, Ordering};
    use std::process::Command;

    use super::*;

    fn assemble(lines: &[String]) -> Vec<u32> {
        assemble_at(WaveSize::W32, lines)
    }

    pub(crate) fn assemble_at(size: WaveSize, lines: &[String]) -> Vec<u32> {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("stel_sim_{}_{call}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let s = dir.join("t.s");
        let o = dir.join("t.o");
        let b = dir.join("t.bin");
        std::fs::write(&s, format!(".text\n{}\n", lines.join("\n"))).unwrap();
        let ok = |c: &mut Command| {
            let name = c.get_program().to_string_lossy().into_owned();
            let out = c
                .output()
                .unwrap_or_else(|e| panic!("{name}: {e}; run the tests inside `nix develop`"));
            let err = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "{name} failed:\n{err}");
        };
        let lanes = format!("+wavefrontsize{}", size.lanes());
        ok(Command::new("clang")
            .args(["-cc1as", "-triple", "amdgcn-amd-amdhsa"])
            .args(["-target-cpu", "gfx1201", "-target-feature", &lanes])
            .args(["-filetype", "obj", "-o"])
            .arg(&o)
            .arg(&s));
        ok(Command::new("llvm-objcopy")
            .args(["-O", "binary", "--only-section=.text"])
            .arg(&o)
            .arg(&b));
        let bytes = std::fs::read(&b).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let chunks = bytes.as_chunks::<4>().0;
        chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
    }

    #[test]
    fn unmodelled_image_modes_are_refused() {
        let lines: Vec<String> = [
            "image_load v[4:5], [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D tfe",
            "image_load v4, [v1, v2], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D d16",
            "image_load v4, [v1], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_2D a16",
            "image_load v4, [v1, v2, v3], s[8:15] dmask:0x1 dim:SQ_RSRC_IMG_CUBE r128",
            "image_sample_lz v[4:5], [v1, v2], s[8:15], s[16:19] dmask:0x1 dim:SQ_RSRC_IMG_2D tfe",
        ]
        .map(String::from)
        .to_vec();
        let words = assemble(&lines);
        let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
        let none = Memory::default();
        for (k, line) in lines.iter().enumerate() {
            let e = prog.fetch(3 * k, &none);
            assert!(matches!(e, Err(SimError::Unsupported(_))), "{line}: {e:?}");
        }
    }

    #[test]
    fn a_gather_of_a_null_image_reads_four_zeros() {
        let gather = "image_gather4_lz v[4:7], [v1, v2], s[8:15], s[16:19] dmask:0x1 \
                      dim:SQ_RSRC_IMG_2D";
        let words = assemble(&[gather, "s_endpgm"].map(String::from));
        let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
        let mut mem = Memory::default();
        let mut wave = Wave::new(WaveSize::W32, 8, false);
        wave.set_sgpr(decode::EXEC_LO, 1);
        (8..20).for_each(|s| wave.set_sgpr(s, 0));
        (0..8).for_each(|v| wave.set_vgpr(v, 0, 7));
        let mut approx = Vec::new();
        let mut env = Env::new(&mut mem, &mut [], &mut approx);
        while wave.step(&mut prog, &mut env).unwrap() != Flow::End {}
        assert_eq!(
            [3, 4, 5, 6, 7].map(|v| wave.v(v, 0).unwrap()),
            [7, 0, 0, 0, 0]
        );
    }

    #[test]
    fn smem_buffer_and_narrow_loads() {
        let lines: Vec<String> = [
            "s_buffer_load_b32 s8, s[4:7], 0x4",
            "s_buffer_load_b32 s9, s[4:7], s2 offset:0x4",
            "s_buffer_load_b32 s10, s[4:7], 0x10",
            "s_buffer_load_u8 s11, s[4:7], 0x5",
            "s_buffer_load_u16 s12, s[4:7], 0x6",
            "s_load_u8 s13, s[0:1], 0x5",
            "s_load_u16 s14, s[0:1], 0x6",
            "s_endpgm",
        ]
        .map(String::from)
        .to_vec();
        let words = assemble(&lines);
        let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
        let mut mem = Memory::default();
        let va = 0x10000u64;
        mem.regions.push((
            va,
            vec![
                0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc,
            ],
        ));
        let rsrc = stel_core::gc::v12_0_rsrc::raw_buffer(va, 12);
        let mut wave = Wave::new(WaveSize::W32, 1, false);
        wave.set_sgpr(0, va as u32);
        wave.set_sgpr(1, (va >> 32) as u32);
        wave.set_sgpr(2, 4);
        for (k, w) in rsrc.into_iter().enumerate() {
            wave.set_sgpr(4 + k as u8, w);
        }
        let mut approx = Vec::new();
        let mut env = Env::new(&mut mem, &mut [], &mut approx);
        while wave.step(&mut prog, &mut env).unwrap() != Flow::End {}
        assert_eq!(wave.s(8), 0x8877_6655);
        assert_eq!(wave.s(9), 0xccbb_aa99);
        assert_eq!(wave.s(10), 0);
        assert_eq!(wave.s(11), 0x66);
        assert_eq!(wave.s(12), 0x8877);
        assert_eq!(wave.s(13), 0x66);
        assert_eq!(wave.s(14), 0x8877);
    }

    #[test]
    fn fma_mix_selects_low_and_high_halves() {
        let lines: Vec<String> = [
            "v_fma_mix_f32 v3, v0, v1, v2 op_sel:[0,0,0] op_sel_hi:[1,1,0]",
            "v_fma_mix_f32 v4, v0, v1, v3 op_sel:[1,1,0] op_sel_hi:[1,1,0]",
            "s_endpgm",
        ]
        .map(String::from)
        .to_vec();
        let words = assemble(&lines);
        let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
        let mut mem = Memory::default();
        let mut wave = Wave::new(WaveSize::W32, 5, false);
        wave.set_sgpr(decode::EXEC_LO, 1);
        // f16(1.5) = 0x3e00, f16(-2.0) = 0xc000; f16(3.0) = 0x4200, f16(4.0) = 0x4400
        wave.set_vgpr(0, 0, 0xc000_3e00);
        wave.set_vgpr(1, 0, 0x4400_4200);
        wave.set_vgpr(2, 0, 0.5f32.to_bits());
        let mut approx = Vec::new();
        let mut env = Env::new(&mut mem, &mut [], &mut approx);
        while wave.step(&mut prog, &mut env).unwrap() != Flow::End {}
        assert_eq!(f32::from_bits(wave.v(3, 0).unwrap()), 5.0);
        assert_eq!(f32::from_bits(wave.v(4, 0).unwrap()), -3.0);
    }

    #[test]
    fn scratch_store_and_load_are_private_per_lane() {
        let lines: Vec<String> = [
            "scratch_store_b32 off, v0, off offset:8",
            "scratch_store_b16 v1, v2, off offset:4",
            "scratch_load_b32 v3, off, off offset:8",
            "scratch_load_u16 v4, v1, off offset:4",
            "scratch_load_u8 v5, v1, off offset:5",
            "s_endpgm",
        ]
        .map(String::from)
        .to_vec();
        let words = assemble(&lines);
        let mut prog = Program::new(Code::Words(&words), Fp::from_float_mode(0).unwrap());
        let mut mem = Memory::default();
        let mut wave = Wave::new(WaveSize::W32, 6, true);
        wave.set_sgpr(decode::EXEC_LO, 0b11);
        wave.set_vgpr(0, 0, 0x1111_2222);
        wave.set_vgpr(0, 1, 0x3333_4444);
        wave.set_vgpr(1, 0, 16);
        wave.set_vgpr(1, 1, 20);
        wave.set_vgpr(2, 0, 0xabcd);
        wave.set_vgpr(2, 1, 0x1234);
        let mut approx = Vec::new();
        let mut env = Env::new(&mut mem, &mut [], &mut approx);
        while wave.step(&mut prog, &mut env).unwrap() != Flow::End {}
        assert_eq!(wave.v(3, 0).unwrap(), 0x1111_2222);
        assert_eq!(wave.v(3, 1).unwrap(), 0x3333_4444);
        assert_eq!(wave.v(4, 0).unwrap(), 0xabcd);
        assert_eq!(wave.v(4, 1).unwrap(), 0x1234);
        assert_eq!(wave.v(5, 0).unwrap(), 0xab);
        assert_eq!(wave.v(5, 1).unwrap(), 0x12);
    }
}
