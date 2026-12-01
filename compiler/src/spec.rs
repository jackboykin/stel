use alloc::format;
use alloc::vec::Vec;

use crate::record::CompileError;
use crate::spirv::{SpvConst, SpvInst, SpvModule, SpvType};
use crate::spirv_defs as spv;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecEntry {
    pub id: u32,
    pub offset: u32,
    pub size: u32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Spec<'a> {
    pub entries: &'a [SpecEntry],
    pub data: &'a [u8],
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
        let at = |ws: &[u32], k: usize| ws.get(k.min(ws.len().saturating_sub(1))).copied();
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
                Some(
                    picks
                        .iter()
                        .map(|&k| both.get(k as usize).copied().unwrap_or(0))
                        .collect(),
                )
            }
            spv::OPSELECT => {
                let (c, t, f) = (words(0)?, words(1)?, words(2)?);
                (0..n)
                    .map(|k| {
                        Some(if at(&c, k)? != 0 {
                            at(&t, k)?
                        } else {
                            at(&f, k)?
                        })
                    })
                    .collect()
            }
            spv::OPSNEGATE | spv::OPNOT | spv::OPLOGICALNOT | spv::OPSCONVERT | spv::OPUCONVERT => {
                let a = words(0)?;
                let one = |x: u32| match op {
                    spv::OPSNEGATE => x.wrapping_neg(),
                    spv::OPNOT => !x,
                    spv::OPLOGICALNOT => u32::from(x == 0),
                    _ => x,
                };
                (0..n).map(|k| Some(one(at(&a, k)?))).collect()
            }
            _ => {
                let (a, b) = (words(0)?, words(1)?);
                (0..n)
                    .map(|k| two(op, at(&a, k)?, at(&b, k)?))
                    .collect::<Option<_>>()
                    .ok_or_else(|| refuse(&format!("operation {op} is not done")))
                    .map(Some)?
            }
        };
        let out = out.ok_or_else(|| refuse("operands of another shape"))?;
        Ok(match (self.ty(ty), out.as_slice()) {
            (Some(SpvType::Bool), &[b]) => SpvConst::Bool(b != 0),
            (Some(SpvType::Int { .. } | SpvType::Float { .. }), &[v]) => SpvConst::Scalar(v),
            _ => SpvConst::Words(out),
        })
    }
}

/// An operation of two 32-bit operands. What SPIR-V leaves undefined, a
/// division by zero or a shift by the width or more, is zero.
fn two(op: u16, a: u32, b: u32) -> Option<u32> {
    let (sa, sb) = (a as i32, b as i32);
    let is = u32::from;
    Some(match op {
        spv::OPIADD => a.wrapping_add(b),
        spv::OPISUB => a.wrapping_sub(b),
        spv::OPIMUL => a.wrapping_mul(b),
        spv::OPUDIV => a.checked_div(b).unwrap_or(0),
        spv::OPUMOD => a.checked_rem(b).unwrap_or(0),
        spv::OPSDIV => sa.checked_div(sb).unwrap_or(0) as u32,
        spv::OPSREM => sa.checked_rem(sb).unwrap_or(0) as u32,
        spv::OPSMOD => sa
            .checked_rem_euclid(sb)
            .map_or(0, |r| if r != 0 && sb < 0 { r + sb } else { r }) as u32,
        spv::OPSHIFTRIGHTLOGICAL => a.checked_shr(b).unwrap_or(0),
        spv::OPSHIFTRIGHTARITHMETIC => sa.checked_shr(b).unwrap_or(0) as u32,
        spv::OPSHIFTLEFTLOGICAL => a.checked_shl(b).unwrap_or(0),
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
