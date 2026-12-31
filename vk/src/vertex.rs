use stel_compiler::{SPLIT_ENTRY_DWORDS, VERTEX_ENTRY_DWORDS};
use stel_core::gc::v12_0_rsrc::{buffer_va, vertex_buffer};
use stel_core::gc::v12_0_rsrc_defs::SQ_BUF_RSRC_WORD1_STRIDE;

use super::format::format;
use super::state_defs::{MAX_VBS, MAX_VERTEX_ATTRIBS};
use super::vk_defs::{
    VK_VERTEX_INPUT_RATE_INSTANCE, VkFormat, VkIndexType, VkVertexInputAttributeDescription,
    VkVertexInputBindingDescription, VkVertexInputBindingDivisorDescription,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Attribute {
    pub binding: u32,
    pub format: VkFormat,
    pub offset: u32,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct VertexInput {
    pub attributes: [Option<Attribute>; MAX_VERTEX_ATTRIBS as usize],
    pub strides: [u32; MAX_VBS as usize],
    /// Bit `b` set: binding `b` advances per instance.
    pub per_instance: u32,
    /// How many instances in a row read the same element of binding `b`
    /// when it advances per instance; 0 has every instance read the first.
    pub divisors: [u32; MAX_VBS as usize],
}

impl Default for VertexInput {
    fn default() -> Self {
        Self {
            attributes: [None; MAX_VERTEX_ATTRIBS as usize],
            strides: [0; MAX_VBS as usize],
            per_instance: 0,
            divisors: [1; MAX_VBS as usize],
        }
    }
}

impl VertexInput {
    /// What a pipeline declares, within the bindings and locations the
    /// driver keeps; one past them is dropped.
    pub(crate) fn new(
        bindings: &[VkVertexInputBindingDescription],
        attributes: &[VkVertexInputAttributeDescription],
        divisors: &[VkVertexInputBindingDivisorDescription],
    ) -> Self {
        let mut input = Self::default();
        for b in bindings.iter().filter(|b| b.binding < MAX_VBS) {
            input.strides[b.binding as usize] = b.stride;
            if b.inputRate == VK_VERTEX_INPUT_RATE_INSTANCE {
                input.per_instance |= 1 << b.binding;
            }
        }
        for d in divisors.iter().filter(|d| d.binding < MAX_VBS) {
            input.divisors[d.binding as usize] = d.divisor;
        }
        for a in attributes
            .iter()
            .filter(|a| a.location < MAX_VERTEX_ATTRIBS)
        {
            input.attributes[a.location as usize] = Some(Attribute {
                binding: a.binding,
                format: a.format,
                offset: a.offset,
            });
        }
        input
    }

    /// The locations whose fetch may legally hang (`VertexTable::hangs`).
    pub(crate) fn may_hang(&self) -> u32 {
        let splits = |a: &Attribute| format(a.format).and_then(|f| f.channel()).is_some();
        (0..).zip(&self.attributes).fold(0, |mask, (l, a)| {
            mask | u32::from(a.as_ref().is_some_and(splits)) << l
        })
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Bound {
    pub va: u64,
    pub bytes: u64,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct IndexBuffer {
    pub va: u64,
    pub bytes: u64,
    pub ty: VkIndexType,
}

pub(crate) type Entry = [u32; VERTEX_ENTRY_DWORDS];

pub(crate) struct VertexTable {
    pub entries: Vec<Entry>,
    /// The locations whose fetch would never return. The card answers a typed
    /// fetch only at a multiple of its element's size, or of 4 if that is
    /// less (seen on navi 48); Vulkan asks for a multiple of a component's.
    pub hangs: u32,
}

/// The table a draw's vertex shader fetches through, an entry a location
/// (`VERTEX_ENTRY_DWORDS`). Its descriptor is the attribute's format over
/// its binding from the attribute's offset, holding the vertices whose
/// attribute lies wholly inside the buffer (radv's per-attribute rule:
/// none when not even one does, one when the stride is 0, which a 0-stride
/// descriptor counts in bytes); an attribute whose binding advances per
/// instance divides by the binding's divisor. A location without an
/// attribute, or whose binding has no buffer, is all zeros, which reads
/// zeros. None for a format with no buffer form.
pub(crate) fn vertex_table(
    input: &VertexInput,
    bound: &[Bound; MAX_VBS as usize],
) -> Option<VertexTable> {
    let used = input
        .attributes
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |l| l + 1);
    let mut entries = vec![[0; VERTEX_ENTRY_DWORDS]; used];
    let mut hangs = 0;
    for (l, (entry, a)) in entries.iter_mut().zip(&input.attributes).enumerate() {
        let Some(a) = a else { continue };
        let b = a.binding as usize;
        if input.per_instance >> b & 1 != 0 {
            let [multiplier, increment, shift] = divide_by(input.divisors[b]);
            entry[4..].copy_from_slice(&[multiplier, increment, shift, 1]);
        }
        let buf = bound[b];
        if buf.va == 0 {
            continue;
        }
        let f = format(a.format)?;
        let stride = input.strides[b];
        let end = a.offset as u64 + f.bytes as u64;
        let records = if buf.bytes < end {
            0
        } else if stride == 0 {
            end
        } else {
            (buf.bytes - end) / stride as u64 + 1
        };
        if records == 0 {
            continue;
        }
        let va = buf.va + a.offset as u64;
        let astray = (va as u32 | stride) & (f.bytes.next_power_of_two().min(4) - 1);
        hangs |= u32::from(astray != 0) << l;
        entry[..4].copy_from_slice(&vertex_buffer(
            va,
            records.min(u32::MAX as u64) as u32,
            stride,
            f.img,
            f.swizzle,
        ));
    }
    Some(VertexTable { entries, hangs })
}

pub(crate) fn split_table(
    table: &[Entry],
    input: &VertexInput,
    split: u32,
) -> Vec<[u32; SPLIT_ENTRY_DWORDS]> {
    let entry = |(l, whole): (usize, &Entry)| {
        let [base, base_and_stride, records, read, step @ ..] = *whole;
        let rsrc = [base, base_and_stride, records, read];
        let mut entry = [0; SPLIT_ENTRY_DWORDS];
        entry[..4].copy_from_slice(&rsrc);
        entry[16..].copy_from_slice(&step);
        if split >> l & 1 != 0
            && records != 0
            && let Some(f) = input.attributes[l].and_then(|a| format(a.format))
        {
            let stride = SQ_BUF_RSRC_WORD1_STRIDE.get(base_and_stride);
            let bytes = u64::from(f.channels[0].1 / 8);
            let one = f.channel();
            for (rsrc_of, from) in entry.as_chunks_mut().0.iter_mut().zip(f.swizzle) {
                let (at, x) = match from {
                    channel @ 0..4 if one.is_some() => (bytes * u64::from(channel), 0),
                    _ => (0, from),
                };
                let (va, img) = (buffer_va(&rsrc) + at, one.unwrap_or(f.img));
                *rsrc_of = vertex_buffer(va, records, stride, img, [x; 4]);
            }
        }
        entry
    };
    table.iter().enumerate().map(entry).collect()
}

/// `n / d` as `(n + increment) * multiplier >> 32 >> shift`, exact for
/// every 32-bit `n` but the largest, as multiplier, increment and shift
/// (Robison, "N-bit unsigned division via N-bit multiply-add"). With
/// `l = floor(log2 d)`, `2^(32 + l) / d` rounded up is the multiplier when
/// its error is at most `2^l`; otherwise it is rounded down and `n` taken
/// one higher. A power of two shifts alone, by a multiplier of all ones
/// over `n + 1`; a divisor of 0 multiplies by 0.
fn divide_by(d: u32) -> [u32; 3] {
    if d == 0 {
        return [0; 3];
    }
    let l = d.ilog2();
    if d.is_power_of_two() {
        return [u32::MAX, 1, l];
    }
    let scale = 1u64 << (32 + l);
    let down = scale / u64::from(d);
    let error = u64::from(d) - (scale - down * u64::from(d));
    match error <= 1 << l {
        true => [(down + 1) as u32, 0, l],
        false => [down as u32, 1, l],
    }
}

#[cfg(test)]
mod tests {
    use stel_core::gc::v12_0_rsrc::{SWIZZLE_0, SWIZZLE_1};
    use stel_core::gc::v12_0_rsrc_defs as d;

    use super::*;
    use crate::vk_defs::{
        VK_FORMAT_A2B10G10R10_UNORM_PACK32, VK_FORMAT_B8G8R8A8_UNORM, VK_FORMAT_R8_UNORM,
        VK_FORMAT_R8G8_UNORM, VK_FORMAT_R8G8B8_UNORM, VK_FORMAT_R8G8B8A8_UNORM, VK_FORMAT_R16_UINT,
        VK_FORMAT_R16G16_SFLOAT, VK_FORMAT_R16G16B16_SFLOAT, VK_FORMAT_R16G16B16A16_UNORM,
        VK_FORMAT_R32G32_SFLOAT, VK_FORMAT_R32G32B32A32_SFLOAT,
    };

    /// Worked from radv's per-attribute rule and mesa's gfx12 buffer
    /// descriptor: rg32 float at offset 8 of a 20-byte-stride binding with
    /// 100 bytes from 0x12_0000_1000 holds (100 - 16) / 20 + 1 = 5
    /// vertices, starts at 0x12_0000_1008 with stride 20 (bit 16) and the
    /// address's high byte, and checks bounds by index (1 at bit 28); the
    /// format is mesa's 32_32_float (61, bit 12) through x, y, 0, 1 (4, 5,
    /// 0, 1 at bits 0, 3, 6, 9). An attribute past the buffer's end is
    /// zeros; a stride of 0 counts the attribute's end in bytes (16) and
    /// checks raw (3 at bit 28). Location 2 reads binding 1 per instance,
    /// each element for three instances.
    #[test]
    fn vertex_descriptors_follow_radvs_per_attribute_rule() {
        let mut input = VertexInput::default();
        let attr = |binding, offset| {
            Some(Attribute {
                binding,
                format: VK_FORMAT_R32G32_SFLOAT,
                offset,
            })
        };
        input.attributes[0] = attr(0, 8);
        input.attributes[1] = attr(0, 96);
        input.attributes[2] = attr(1, 8);
        input.strides[0] = 20;
        input.per_instance = 0b10;
        input.divisors[1] = 3;
        let mut bound = [Bound::default(); MAX_VBS as usize];
        let buf = Bound {
            va: 0x12_0000_1000,
            bytes: 100,
        };
        bound[0] = buf;
        bound[1] = buf;
        let t = vertex_table(&input, &bound).unwrap().entries;
        let w3 = 0x1000_0000 | 50 << 12 | 4 | 5 << 3 | 1 << 9;
        assert_eq!(t[0], [0x0000_1008, 0x12 | 20 << 16, 5, w3, 0, 0, 0, 0]);
        assert_eq!(t[1], [0; 8]);
        let raw = (w3 & !0x3000_0000) | 0x3000_0000;
        assert_eq!(t[2][..4], [0x0000_1008, 0x12, 16, raw]);
        let [multiplier, increment, shift] = divide_by(3);
        assert_eq!(t[2][4..], [multiplier, increment, shift, 1]);
    }

    fn attribute(format: VkFormat, offset: u32, stride: u32) -> VertexInput {
        let mut input = VertexInput::default();
        input.attributes[3] = Some(Attribute {
            binding: 0,
            format,
            offset,
        });
        input.strides[0] = stride;
        input
    }

    const BOUND: Bound = Bound {
        va: 0x12_0000_1000,
        bytes: 100,
    };

    fn bound() -> [Bound; MAX_VBS as usize] {
        let mut bound = [Bound::default(); MAX_VBS as usize];
        bound[0] = BOUND;
        bound
    }

    #[test]
    fn a_whole_fetch_the_card_does_not_answer_is_known() {
        type Places = &'static [(u32, u32)];
        let cases: [(VkFormat, [Places; 2]); 9] = [
            (VK_FORMAT_R8_UNORM, [&[(1, 1), (3, 3)], &[]]),
            (VK_FORMAT_R16_UINT, [&[(2, 2), (4, 6)], &[]]),
            (VK_FORMAT_R32G32B32A32_SFLOAT, [&[(4, 20)], &[]]),
            (
                VK_FORMAT_R8G8_UNORM,
                [&[(2, 2), (0, 4)], &[(1, 2), (3, 2), (0, 3)]],
            ),
            (
                VK_FORMAT_R8G8B8A8_UNORM,
                [&[(4, 4), (0, 8)], &[(1, 4), (2, 4), (3, 4), (0, 5), (0, 6)]],
            ),
            (
                VK_FORMAT_R8G8B8_UNORM,
                [&[(4, 4), (0, 8)], &[(1, 4), (3, 4), (0, 3)]],
            ),
            (
                VK_FORMAT_R16G16_SFLOAT,
                [&[(4, 4), (0, 8)], &[(2, 4), (6, 4), (0, 6)]],
            ),
            (
                VK_FORMAT_R16G16B16_SFLOAT,
                [&[(4, 8), (0, 12)], &[(2, 8), (0, 6)]],
            ),
            (
                VK_FORMAT_R16G16B16A16_UNORM,
                [&[(4, 8), (0, 12)], &[(2, 8), (6, 8), (0, 10)]],
            ),
        ];
        for (format, [answered, not]) in cases {
            let hangs = |&(offset, stride): &(u32, u32)| {
                let input = attribute(format, offset, stride);
                let hangs = vertex_table(&input, &bound()).unwrap().hangs;
                assert_eq!(hangs & !input.may_hang(), 0);
                hangs == 1 << 3
            };
            assert!(!answered.iter().any(hangs), "{format}");
            assert!(not.iter().all(hangs), "{format}");
        }
        let packed = attribute(VK_FORMAT_A2B10G10R10_UNORM_PACK32, 0, 4);
        assert_eq!(packed.may_hang(), 0);
    }

    #[test]
    fn a_split_attribute_has_a_descriptor_a_component() {
        let mut input = attribute(VK_FORMAT_B8G8R8A8_UNORM, 1, 7);
        input.attributes[0] = Some(Attribute {
            binding: 0,
            format: VK_FORMAT_R16G16_SFLOAT,
            offset: 2,
        });
        input.attributes[1] = Some(Attribute {
            binding: 0,
            format: VK_FORMAT_R32G32_SFLOAT,
            offset: 8,
        });
        input.per_instance = 1;
        assert_eq!(input.may_hang(), 0b1001);
        let t = vertex_table(&input, &bound()).unwrap();
        assert_eq!(t.hangs, 0b1001 | 1 << 1);
        let t = split_table(&t.entries, &input, 0b1001);
        let fetch =
            |at: u64, records, img, x| vertex_buffer(BOUND.va + at, records, 7, img, [x; 4]);
        let byte = |at| fetch(at, 14, d::GFX11_FORMAT_8_UNORM, 0);
        assert_eq!(
            t[3][..16],
            *[byte(3), byte(2), byte(1), byte(4)].as_flattened()
        );
        let half = |at, x| fetch(at, 14, d::GFX11_FORMAT_16_FLOAT, x);
        let halves = [
            half(2, 0),
            half(4, 0),
            half(2, SWIZZLE_0),
            half(2, SWIZZLE_1),
        ];
        assert_eq!(t[0][..16], *halves.as_flattened());
        let whole = vertex_buffer(
            BOUND.va + 8,
            13,
            7,
            d::GFX11_FORMAT_32_32_FLOAT,
            [0, 1, SWIZZLE_0, SWIZZLE_1],
        );
        assert_eq!((&t[1][..4], &t[1][4..16]), (&whole[..], &[0; 12][..]));
        assert_eq!(t[2], [0; SPLIT_ENTRY_DWORDS]);
        for l in [0, 1, 3] {
            assert_eq!(t[l][16..], [u32::MAX, 1, 0, 1]);
        }
    }

    #[test]
    fn a_format_with_no_channel_alone_is_fetched_whole_for_each() {
        let img = format(VK_FORMAT_A2B10G10R10_UNORM_PACK32).unwrap().img;
        let input = attribute(VK_FORMAT_A2B10G10R10_UNORM_PACK32, 8, 12);
        let t = vertex_table(&input, &bound()).unwrap();
        let t = split_table(&t.entries, &input, u32::MAX);
        let each = [0, 1, 2, 3].map(|c| vertex_buffer(BOUND.va + 8, 8, 12, img, [c; 4]));
        assert_eq!(t[3][..16], *each.as_flattened());
    }

    /// The shader's division, as it runs: a 32-bit add, the high half of
    /// a 32 by 32-bit product, and a shift.
    fn divided(n: u32, d: u32) -> u32 {
        let [multiplier, increment, shift] = divide_by(d);
        let product = u64::from(n.wrapping_add(increment)) * u64::from(multiplier);
        ((product >> 32) as u32) >> shift
    }

    /// Every divisor up to 4096 and the widest ones, each at the edges of
    /// its quotients; then a sweep of pairs. A divisor of 0 gives 0.
    #[test]
    fn the_shaders_division_is_exact() {
        let wide = [
            u32::MAX,
            u32::MAX - 1,
            1 << 31,
            (1 << 31) + 1,
            3 << 30,
            0x8000_0001,
        ];
        for d in (1..=4096).chain(wide) {
            let near = |q: u32| [q.wrapping_mul(d).wrapping_sub(1), q.wrapping_mul(d)];
            let edges = (0..64)
                .chain([u32::MAX / d, u32::MAX / d - 1])
                .flat_map(near);
            for n in edges.chain([0, 1, u32::MAX - 1]).filter(|&n| n < u32::MAX) {
                assert_eq!(divided(n, d), n / d, "{n} / {d}");
            }
        }
        let mut x = 0x2545_f491_4f6c_dd1du64;
        for _ in 0..1_000_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let (n, d) = ((x as u32).min(u32::MAX - 1), (x >> 32) as u32 >> (x & 31));
            assert_eq!(divided(n, d.max(1)), n / d.max(1), "{n} / {d}");
        }
        assert_eq!(divided(12345, 0), 0);
    }
}
