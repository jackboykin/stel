use stel_compiler::VERTEX_ENTRY_DWORDS;
use stel_core::gc::v12_0_rsrc::vertex_buffer;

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
) -> Option<Vec<Entry>> {
    let used = input
        .attributes
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |l| l + 1);
    let mut table = vec![[0; VERTEX_ENTRY_DWORDS]; used];
    for (entry, a) in table.iter_mut().zip(&input.attributes) {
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
        entry[..4].copy_from_slice(&vertex_buffer(
            buf.va + a.offset as u64,
            records.min(u32::MAX as u64) as u32,
            stride,
            f.img,
            f.swizzle,
        ));
    }
    Some(table)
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
    use super::*;
    use crate::vk_defs::VK_FORMAT_R32G32_SFLOAT;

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
        let t = vertex_table(&input, &bound).unwrap();
        let w3 = 0x1000_0000 | 50 << 12 | 4 | 5 << 3 | 1 << 9;
        assert_eq!(t[0], [0x0000_1008, 0x12 | 20 << 16, 5, w3, 0, 0, 0, 0]);
        assert_eq!(t[1], [0; 8]);
        let raw = (w3 & !0x3000_0000) | 0x3000_0000;
        assert_eq!(t[2][..4], [0x0000_1008, 0x12, 16, raw]);
        let [multiplier, increment, shift] = divide_by(3);
        assert_eq!(t[2][4..], [multiplier, increment, shift, 1]);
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
