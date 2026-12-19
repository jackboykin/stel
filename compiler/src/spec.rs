use alloc::format;
use alloc::vec::Vec;

use crate::gfx12::encode::{MAX_SGPRS, MAX_VGPRS};
use crate::opt::single_of_half;
use crate::record::CompileError;
use crate::spirv::{SpvConst, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SpecEntry {
    pub id: u32,
    pub offset: u32,
    pub size: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Regs {
    pub sgprs: u8,
    pub vgprs: u16,
}

impl Default for Regs {
    fn default() -> Self {
        Self {
            sgprs: MAX_SGPRS,
            vgprs: MAX_VGPRS,
        }
    }
}

impl Regs {
    /// `<sgprs>,<vgprs>`, either left out for the card's: `24,`, `,96`.
    pub fn parse(text: &str) -> Option<Self> {
        let (s, v) = text.split_once(',')?;
        let card = Self::default();
        let count = |t: &str, most: u16| match t.trim() {
            "" => Some(most),
            t => Some(t.parse::<u16>().ok()?.min(most)),
        };
        Some(Self {
            sgprs: count(s, card.sgprs.into())? as u8,
            vgprs: count(v, card.vgprs)?,
        })
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Spec<'a> {
    pub entries: &'a [SpecEntry],
    pub data: &'a [u8],
    pub regs: Regs,
}

impl Spec<'_> {
    pub(crate) fn value(&self, id: u32) -> Option<u64> {
        let e = self.entries.iter().find(|e| e.id == id)?;
        let from = e.offset as usize;
        let bytes = self.data.get(from..from.checked_add(e.size as usize)?)?;
        let mut le = [0u8; 8];
        let n = bytes.len().min(8);
        le[..n].copy_from_slice(&bytes[..n]);
        Some(u64::from_le_bytes(le))
    }
}

impl SpvModule {
    pub fn const_words(&self, id: u32) -> Option<Vec<u32>> {
        let c = self.constant(id)?;
        match &c.val {
            SpvConst::Bool(b) => Some(Vec::from([u32::from(*b)])),
            SpvConst::Scalar(v) => Some(Vec::from([*v])),
            SpvConst::Words(ws) => Some(ws.clone()),
            SpvConst::Composite(parts) if let Ok(Some(_)) = self.coop(c.ty) => {
                match self.const_words(*parts.first()?)?[..] {
                    [w] => Some(alloc::vec![w; self.wave.matrix_elems()]),
                    _ => None,
                }
            }
            SpvConst::Composite(parts) => {
                let mut ws = Vec::new();
                for &p in parts {
                    ws.extend(self.const_words(p)?);
                }
                Some(ws)
            }
            SpvConst::Null | SpvConst::Undef => Some(alloc::vec![0; self.components(c.ty).ok()?]),
            SpvConst::Scalar64(v) => Some(Vec::from([*v as u32, (*v >> 32) as u32])),
        }
    }

    pub(crate) fn fold(&self, inst: &SpvInst) -> Result<SpvConst, CompileError> {
        let refuse = |why: &str| CompileError::new(format!("OpSpecConstantOp: {why}"));
        let (Some(ty), Some((&op, operands))) = (inst.ty, inst.operands.split_first()) else {
            return Err(refuse("no operation"));
        };
        let op = u16::try_from(op).map_err(|_| refuse("no such operation"))?;
        let words = |k: usize| {
            let id = operands
                .get(k)
                .ok_or_else(|| refuse("an operand is missing"))?;
            self.const_words(*id)
                .ok_or_else(|| refuse("an operand that is no constant of words"))
        };
        let n = self.components(ty)?;
        let dwords = |bits: u32| if bits == 64 { 2 } else { 1 };
        let per = dwords(self.scalar_bits(ty));
        let scalars = |k: usize| {
            let bits = (operands.get(k))
                .and_then(|&id| self.constant(id))
                .map_or(32, |c| self.scalar_bits(c.ty));
            let whole = |c: &[u32]| c.iter().rev().fold(0, |v, &w| v << 32 | u64::from(w));
            let each: Vec<u64> = words(k)?.chunks(dwords(bits)).map(whole).collect();
            Ok::<_, CompileError>((bits, each))
        };
        let out: Option<Vec<u32>> = match op {
            spv::OPCOMPOSITEEXTRACT => {
                let whole = words(0)?;
                let whole_ty = (operands.first())
                    .and_then(|&id| self.constant(id))
                    .map_or(0, |c| c.ty);
                let (base, _) = self.part(whole_ty, &operands[1..])?;
                whole.get(base..base + n).map(<[u32]>::to_vec)
            }
            spv::OPCOMPOSITEINSERT => {
                let (part, mut whole) = (words(0)?, words(1)?);
                let (base, _) = self.part(ty, &operands[2..])?;
                whole
                    .get_mut(base..base + part.len())
                    .map(|to| to.copy_from_slice(&part))
                    .map(|()| whole)
            }
            spv::OPVECTORSHUFFLE => {
                let both = [words(0)?, words(1)?].concat();
                let picks = operands.get(2..).unwrap_or(&[]);
                let from = |&k: &u32| (0..per).map(move |word| k as usize * per + word);
                Some(
                    (picks.iter().flat_map(from))
                        .map(|k| both.get(k).copied().unwrap_or(0))
                        .collect(),
                )
            }
            spv::OPSELECT => {
                let c = words(0)?;
                let t = words(1)?;
                let f = words(2)?;
                (0..n)
                    .map(|k| {
                        Some(if *c.get(k * c.len() / n)? != 0 {
                            *t.get(k)?
                        } else {
                            *f.get(k)?
                        })
                    })
                    .collect()
            }
            _ => {
                let (bits, a) = scalars(0)?;
                let unary = matches!(
                    op,
                    spv::OPSNEGATE
                        | spv::OPNOT
                        | spv::OPLOGICALNOT
                        | spv::OPSCONVERT
                        | spv::OPUCONVERT
                        | spv::OPFCONVERT
                );
                let (by_bits, b) = if unary {
                    (bits, a.clone())
                } else {
                    scalars(1)?
                };
                let folded: Option<Vec<u64>> = (a.iter().zip(&b))
                    .map(|(&a, &b)| fold_scalar(op, bits, a, by_bits, b, self.scalar_bits(ty)))
                    .collect();
                let folded =
                    folded.ok_or_else(|| refuse(&format!("operation {op} is not done")))?;
                Some(
                    (folded.iter())
                        .flat_map(|&v| [v as u32, (v >> 32) as u32].into_iter().take(per))
                        .collect(),
                )
            }
        };
        let out = out.ok_or_else(|| refuse("operands of another shape"))?;
        Ok(match (self.ty(ty), out.as_slice()) {
            (Some(SpvType::Bool), &[b]) => SpvConst::Bool(b != 0),
            (Some(SpvType::Int { .. } | SpvType::Float { .. }), &[v]) => SpvConst::Scalar(v),
            (Some(SpvType::Int { .. } | SpvType::Float { .. }), &[lo, hi]) => {
                SpvConst::Scalar64(u64::from(hi) << 32 | u64::from(lo))
            }
            _ => SpvConst::Words(out),
        })
    }
}

impl SpvModule {
    fn scalar_bits(&self, ty: u32) -> u32 {
        match self.ty(ty) {
            Some(&SpvType::Vector { elem, .. }) => self.scalar_bits(elem),
            Some(&SpvType::Int { bits, .. } | &SpvType::Float { bits, .. }) => bits,
            _ => 32,
        }
    }
}

/// Folds `op` over `a` and `b`, of `bits` and `by_bits`, to `to` bits.
/// What SPIR-V leaves undefined, a division by zero or a shift by the
/// width or more, is zero.
fn fold_scalar(op: u16, bits: u32, a: u64, by_bits: u32, b: u64, to: u32) -> Option<u64> {
    let unsigned = |x: u64, bits: u32| x << (64 - bits) >> (64 - bits);
    let signed = |x: u64, bits: u32| (x << (64 - bits)) as i64 >> (64 - bits);
    let (sa, sb) = (signed(a, bits), signed(b, by_bits));
    let (a, b) = (unsigned(a, bits), unsigned(b, by_bits));
    let is = u64::from;
    let by = u32::try_from(b).ok().filter(|&by| by < bits);
    Some(match op {
        spv::OPSNEGATE => a.wrapping_neg(),
        spv::OPNOT => !a,
        spv::OPLOGICALNOT => is(a == 0),
        spv::OPSCONVERT => sa as u64,
        spv::OPUCONVERT => a,
        spv::OPFCONVERT => float_at(to, float_of(bits, a)),
        spv::OPIADD => a.wrapping_add(b),
        spv::OPISUB => a.wrapping_sub(b),
        spv::OPIMUL => a.wrapping_mul(b),
        spv::OPUDIV => a.checked_div(b).unwrap_or(0),
        spv::OPUMOD => a.checked_rem(b).unwrap_or(0),
        spv::OPSDIV => sa.checked_div(sb).unwrap_or(0) as u64,
        spv::OPSREM => sa.checked_rem(sb).unwrap_or(0) as u64,
        spv::OPSMOD => sa
            .checked_rem_euclid(sb)
            .map_or(0, |r| if r != 0 && sb < 0 { r + sb } else { r }) as u64,
        spv::OPSHIFTRIGHTLOGICAL => by.map_or(0, |by| a >> by),
        spv::OPSHIFTRIGHTARITHMETIC => by.map_or(0, |by| (sa >> by) as u64),
        spv::OPSHIFTLEFTLOGICAL => by.map_or(0, |by| a << by),
        spv::OPBITWISEOR | spv::OPLOGICALOR => a | b,
        spv::OPBITWISEXOR => a ^ b,
        spv::OPBITWISEAND | spv::OPLOGICALAND => a & b,
        spv::OPIEQUAL | spv::OPLOGICALEQUAL => is(a == b),
        spv::OPINOTEQUAL | spv::OPLOGICALNOTEQUAL => is(a != b),
        spv::OPULESSTHAN => is(a < b),
        spv::OPULESSTHANEQUAL => is(a <= b),
        spv::OPUGREATERTHAN => is(a > b),
        spv::OPUGREATERTHANEQUAL => is(a >= b),
        spv::OPSLESSTHAN => is(sa < sb),
        spv::OPSLESSTHANEQUAL => is(sa <= sb),
        spv::OPSGREATERTHAN => is(sa > sb),
        spv::OPSGREATERTHANEQUAL => is(sa >= sb),
        _ => return None,
    })
}

fn float_of(bits: u32, x: u64) -> f64 {
    match bits {
        16 => f64::from(f32::from_bits(single_of_half(x as u32))),
        32 => f64::from(f32::from_bits(x as u32)),
        _ => f64::from_bits(x),
    }
}

fn float_at(bits: u32, x: f64) -> u64 {
    match bits {
        16 => half_of(x),
        32 => u64::from((x as f32).to_bits()),
        _ => x.to_bits(),
    }
}

fn half_of(x: f64) -> u64 {
    let b = x.to_bits();
    let sign = b >> 48 & 0x8000;
    let (exp, frac) = ((b >> 52 & 0x7ff) as i32, b & ((1 << 52) - 1));
    if exp == 0x7ff {
        return sign | 0x7c00 | if frac != 0 { 0x200 } else { 0 };
    }
    let e = exp - 1008;
    if e >= 31 {
        return sign | 0x7c00;
    }
    let shift = if e >= 1 { 42 } else { 43 - e };
    if exp == 0 || shift > 54 {
        return sign;
    }
    let m = frac | 1 << 52;
    let kept = m >> shift;
    let lost = m & ((1 << shift) - 1);
    let half = 1 << (shift - 1);
    let up = lost > half || (lost == half && kept & 1 == 1);
    let base = if e >= 1 { (e as u64 - 1) << 10 } else { 0 };
    sign | (base + kept + u64::from(up))
}
