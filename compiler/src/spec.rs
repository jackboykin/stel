use alloc::format;
use alloc::vec::Vec;

use crate::gfx12::encode::{MAX_SGPRS, MAX_VGPRS};
use crate::record::CompileError;
use crate::spirv::{FloatEncoding, SpvConst, SpvInst, SpvModule, SpvType};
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
    /// The vertex stage hands each primitive's id to the pixel stage, which
    /// reads `PrimitiveId`.
    pub primitive_id: bool,
    /// The locations a vertex shader fetches a component at a time. Its table's
    /// entries are then [`SPLIT_ENTRY_DWORDS`](crate::SPLIT_ENTRY_DWORDS) long.
    pub split_inputs: u32,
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
                let from = (operands.first())
                    .and_then(|&id| self.constant(id))
                    .and_then(|c| self.form(c.ty));
                let folded: Option<Vec<u64>> = match (op, from, self.form(ty)) {
                    (spv::OPFCONVERT, Some(from), Some(to)) => {
                        Some(a.iter().map(|&a| to.bits(from.value(a))).collect())
                    }
                    (spv::OPFCONVERT, ..) => None,
                    _ => (a.iter().zip(&b))
                        .map(|(&a, &b)| fold_scalar(op, bits, a, by_bits, b))
                        .collect(),
                };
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

    fn form(&self, ty: u32) -> Option<Form> {
        let form = |exp, frac, ieee| Some(Form { exp, frac, ieee });
        match self.ty(ty)? {
            &SpvType::Vector { elem, .. } => self.form(elem),
            SpvType::Float { bits: 8, encoding } => match encoding {
                FloatEncoding::E4M3 => form(4, 3, false),
                FloatEncoding::E5M2 => form(5, 2, true),
                FloatEncoding::Ieee => None,
            },
            SpvType::Float { bits: 16, .. } => form(5, 10, true),
            SpvType::Float { bits: 32, .. } => form(8, 23, true),
            SpvType::Float { bits: 64, .. } => form(11, 52, true),
            _ => None,
        }
    }
}

/// How a binary float is laid out: its exponent's bits and its fraction's,
/// and whether its greatest exponent holds the infinities and the NaNs.
/// E4M3 gives that exponent to values, but for its last code, the one NaN:
/// what is too great for it is that NaN, as the card converts.
#[derive(Clone, Copy)]
struct Form {
    exp: u32,
    frac: u32,
    ieee: bool,
}

const HALF: Form = Form {
    exp: 5,
    frac: 10,
    ieee: true,
};

pub fn half_of_single(bits: u32) -> u32 {
    HALF.bits(f32::from_bits(bits).into()) as u32
}

const DOUBLE: Form = Form {
    exp: 11,
    frac: 52,
    ieee: true,
};

impl Form {
    fn bias(self) -> i32 {
        (1 << (self.exp - 1)) - 1
    }

    /// The codes of an infinity and of a NaN, without their sign.
    fn specials(self) -> (u64, u64) {
        let top = ((1 << self.exp) - 1) << self.frac;
        match self.ieee {
            true => (top, top | 1 << (self.frac - 1)),
            false => (top | ((1 << self.frac) - 1), top | ((1 << self.frac) - 1)),
        }
    }

    fn value(self, x: u64) -> f64 {
        let (sign, mag) = (
            x >> (self.exp + self.frac) & 1,
            x & ((1 << (self.exp + self.frac)) - 1),
        );
        let (exp, frac) = ((mag >> self.frac) as i32, mag & ((1 << self.frac) - 1));
        let (inf, nan) = self.specials();
        let up = DOUBLE.frac - self.frac;
        let double = |exp: i32, frac: u64| (exp as u64) << DOUBLE.frac | frac;
        let bits = if mag >= inf {
            let (inf64, nan64) = DOUBLE.specials();
            if mag == inf && inf != nan {
                inf64
            } else {
                nan64
            }
        } else if exp != 0 {
            double(exp - self.bias() + DOUBLE.bias(), frac << up)
        } else if frac == 0 || self.exp == DOUBLE.exp {
            frac
        } else {
            // A subnormal is its fraction at the least exponent; a double
            // holds it as a normal, from its leading one.
            let lead = 63 - frac.leading_zeros();
            let exp = 1 - self.bias() - self.frac as i32 + lead as i32 + DOUBLE.bias();
            double(exp, frac << (DOUBLE.frac - lead) & ((1 << DOUBLE.frac) - 1))
        };
        f64::from_bits(sign << 63 | bits)
    }

    /// The nearest code to `x`, ties to even.
    fn bits(self, x: f64) -> u64 {
        let b = x.to_bits();
        if self.exp == DOUBLE.exp {
            return b;
        }
        let sign = (b >> 63) << (self.exp + self.frac);
        let (exp, frac) = ((b >> 52 & 0x7ff) as i32, b & ((1 << 52) - 1));
        let (inf, nan) = self.specials();
        if exp == 0x7ff {
            return sign | if frac != 0 { nan } else { inf };
        }
        let e = exp - (DOUBLE.bias() - self.bias());
        if e > (inf >> self.frac) as i32 - i32::from(self.ieee) {
            return sign | inf;
        }
        let shift = if e >= 1 {
            52 - self.frac as i32
        } else {
            53 - self.frac as i32 - e
        };
        if exp == 0 || shift > 54 {
            return sign;
        }
        let m = frac | 1 << 52;
        let kept = m >> shift;
        let lost = m & ((1 << shift) - 1);
        let half = 1 << (shift - 1);
        let up = lost > half || (lost == half && kept & 1 == 1);
        let base = if e >= 1 {
            (e as u64 - 1) << self.frac
        } else {
            0
        };
        sign | (base + kept + u64::from(up)).min(inf)
    }
}

/// Folds `op` over `a` and `b`, of `bits` and `by_bits`. What SPIR-V
/// leaves undefined, a division by zero or a shift by the width or more,
/// is zero.
fn fold_scalar(op: u16, bits: u32, a: u64, by_bits: u32, b: u64) -> Option<u64> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::opt::single_of_half;

    const E4M3: Form = Form {
        exp: 4,
        frac: 3,
        ieee: false,
    };
    const E5M2: Form = Form {
        exp: 5,
        frac: 2,
        ieee: true,
    };
    const SINGLE: Form = Form {
        exp: 8,
        frac: 23,
        ieee: true,
    };

    #[test]
    fn every_code_of_a_small_float_is_its_values_code() {
        for form in [E4M3, E5M2, HALF] {
            let (inf, _) = form.specials();
            for code in 0..1u64 << (1 + form.exp + form.frac) {
                let mag = code & ((1 << (form.exp + form.frac)) - 1);
                let v = form.value(code);
                assert_eq!(
                    v.is_nan(),
                    mag > inf || (mag == inf && !form.ieee),
                    "{code:#x}"
                );
                if !v.is_nan() {
                    assert_eq!(form.bits(v), code, "{code:#x}");
                }
            }
        }
    }

    #[test]
    fn a_half_and_a_single_are_read_as_the_host_reads_them() {
        for h in 0..=u16::MAX {
            let want = f32::from_bits(single_of_half(u32::from(h)));
            let got = HALF.value(u64::from(h));
            assert!(
                got == f64::from(want) || (got.is_nan() && want.is_nan()),
                "{h:#x}"
            );
        }
        let mut x = 0x1234_5678u32;
        for _ in 0..100_000 {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let f = f32::from_bits(x);
            let d = SINGLE.value(u64::from(x));
            assert!(d == f64::from(f) || (d.is_nan() && f.is_nan()), "{x:#x}");
            // A double between two singles rounds as the host's cast does.
            let between = f64::from_bits(f64::from(f).to_bits() ^ u64::from(x >> 3) << 3);
            if !between.is_nan() {
                assert_eq!(SINGLE.bits(between), u64::from((between as f32).to_bits()));
            }
        }
    }

    #[test]
    fn a_small_float_rounds_to_even_and_overflows_as_its_form_does() {
        assert_eq!(E4M3.bits(2.0), 0x40);
        assert_eq!(E5M2.bits(2.0), 0x40);
        assert_eq!(E4M3.bits(-1.0), 0xb8);
        // 1.0625 lies halfway between 1.0 and 1.125: to the even code.
        assert_eq!(E4M3.bits(1.0625), 0x38);
        assert_eq!(E4M3.bits(1.1875), 0x3a);
        // The greatest E4M3 is 448; past it there is only the NaN.
        assert_eq!(E4M3.bits(448.0), 0x7e);
        assert_eq!(E4M3.bits(1.0e3), 0x7f);
        assert_eq!(E4M3.bits(f64::INFINITY), 0x7f);
        assert_eq!(E5M2.bits(1.0e9), 0x7c);
        assert_eq!(E5M2.bits(f64::NAN) & 0x7f, 0x7e);
        // The least subnormal, and half of it, which is a tie with zero.
        assert_eq!(E4M3.bits(1.0 / 512.0), 0x01);
        assert_eq!(E4M3.bits(1.0 / 1024.0), 0x00);
    }
}
