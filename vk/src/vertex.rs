use stel_core::gc::v12_0_rsrc::{SQ_BUF_RSRC_DWORDS, vertex_buffer};

use super::format_defs::format;
use super::state_defs::{MAX_VBS, MAX_VERTEX_ATTRIBS};
use super::vk_defs::{
    VK_VERTEX_INPUT_RATE_INSTANCE, VkFormat, VkIndexType, VkVertexInputAttributeDescription,
    VkVertexInputBindingDescription,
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
}

impl Default for VertexInput {
    fn default() -> Self {
        Self {
            attributes: [None; MAX_VERTEX_ATTRIBS as usize],
            strides: [0; MAX_VBS as usize],
            per_instance: 0,
        }
    }
}

impl VertexInput {
    /// What a pipeline declares, within the bindings and locations the
    /// driver keeps; one past them is dropped.
    pub(crate) fn new(
        bindings: &[VkVertexInputBindingDescription],
        attributes: &[VkVertexInputAttributeDescription],
    ) -> Self {
        let mut input = Self::default();
        for b in bindings.iter().filter(|b| b.binding < MAX_VBS) {
            input.strides[b.binding as usize] = b.stride;
            if b.inputRate == VK_VERTEX_INPUT_RATE_INSTANCE {
                input.per_instance |= 1 << b.binding;
            }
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

pub(crate) struct VertexTable {
    pub descriptors: Vec<[u32; SQ_BUF_RSRC_DWORDS]>,
    pub per_instance: u32,
}

/// The descriptors a draw's vertex shader fetches through: for each
/// location, the attribute's format over its binding from the attribute's
/// offset, holding the vertices whose attribute lies wholly inside the
/// buffer (radv's per-attribute rule: none when not even one does, one
/// when the stride is 0, which a 0-stride descriptor counts in bytes). A
/// location without an attribute, or whose binding has no buffer, is all
/// zeros, which reads zeros. None for a format with no buffer form.
pub(crate) fn vertex_table(
    input: &VertexInput,
    bound: &[Bound; MAX_VBS as usize],
) -> Option<VertexTable> {
    let used = input
        .attributes
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |l| l + 1);
    let mut table = VertexTable {
        descriptors: vec![[0; SQ_BUF_RSRC_DWORDS]; used],
        per_instance: 0,
    };
    for (l, a) in input.attributes[..used].iter().enumerate() {
        let Some(a) = a else { continue };
        let b = a.binding as usize;
        table.per_instance |= (input.per_instance >> b & 1) << l;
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
        table.descriptors[l] = vertex_buffer(
            buf.va + a.offset as u64,
            records.min(u32::MAX as u64) as u32,
            stride,
            f.img,
            f.swizzle,
        );
    }
    Some(table)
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
    /// checks raw (3 at bit 28). Location 2 reads binding 1 per instance.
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
        let mut bound = [Bound::default(); MAX_VBS as usize];
        let buf = Bound {
            va: 0x12_0000_1000,
            bytes: 100,
        };
        bound[0] = buf;
        bound[1] = buf;
        let t = vertex_table(&input, &bound).unwrap();
        let w3 = 0x1000_0000 | 50 << 12 | 4 | 5 << 3 | 1 << 9;
        assert_eq!(t.descriptors[0], [0x0000_1008, 0x12 | 20 << 16, 5, w3]);
        assert_eq!(t.descriptors[1], [0; 4]);
        let raw = (w3 & !0x3000_0000) | 0x3000_0000;
        assert_eq!(t.descriptors[2], [0x0000_1008, 0x12, 16, raw]);
        assert_eq!(t.per_instance, 0b100);
    }
}
