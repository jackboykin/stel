//! Transform feedback (`VK_EXT_transform_feedback`). A capturing vertex
//! shader finds its place in each bound buffer by an ordered add over a
//! state block, one subgroup after another in primitive order, and stores
//! its primitives' vertices there (`stel_compiler::XFB_TABLE_DWORDS`).
//! Begin readies the block and the card's ordered ids; end hands each
//! buffer's place to its counter.

use stel_compiler::{XFB_BUFFERS, XFB_TABLE_DWORDS};
use stel_core::gc::v12_0_regs as r;
use stel_core::gc::v12_0_rsrc::raw_buffer;

use super::cmd::CommandBuffer;
use super::draw::UCONFIG;
use super::shader::set_regs;
use super::vertex::Bound;
use super::vk_defs::{
    VK_ERROR_UNKNOWN, VK_PRIMITIVE_TOPOLOGY_LINE_LIST,
    VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP,
    VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY, VK_PRIMITIVE_TOPOLOGY_POINT_LIST,
    VkPrimitiveTopology,
};

#[derive(Clone, Copy, Default)]
pub(crate) struct Xfb {
    pub bound: [Bound; XFB_BUFFERS],
    /// The state block, while transform feedback is active.
    pub active: Option<u64>,
}

/// Four `{ ordered id, claimed bytes }` pairs, one a buffer, then each
/// buffer's written end, within one 64-byte block, where the ordered add is
/// fastest.
const STATE_BYTES: u64 = 12 * XFB_BUFFERS as u64;
const STATE_ALIGN: u64 = 64;

/// The table a capturing vertex shader reads at a draw. A buffer holds no
/// bytes while transform feedback is not active, so nothing is captured
/// and no subgroup takes a place.
pub(crate) fn table(x: &Xfb, topology: VkPrimitiveTopology) -> [u32; XFB_TABLE_DWORDS] {
    let mut t = [0; XFB_TABLE_DWORDS];
    let state = x.active.unwrap_or(0);
    for (words, b) in t.as_chunks_mut::<4>().0.iter_mut().zip(&x.bound) {
        let bytes = match x.active {
            Some(_) => u32::try_from(b.bytes).unwrap_or(u32::MAX),
            None => 0,
        };
        words.copy_from_slice(&raw_buffer(b.va, bytes));
    }
    t[16] = state as u32;
    t[17] = (state >> 32) as u32;
    t[18] = vertices(topology);
    t
}

/// The vertices a primitive the topology draws has, as it is captured.
fn vertices(topology: VkPrimitiveTopology) -> u32 {
    match topology {
        VK_PRIMITIVE_TOPOLOGY_POINT_LIST => 1,
        VK_PRIMITIVE_TOPOLOGY_LINE_LIST
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP
        | VK_PRIMITIVE_TOPOLOGY_LINE_LIST_WITH_ADJACENCY
        | VK_PRIMITIVE_TOPOLOGY_LINE_STRIP_WITH_ADJACENCY => 2,
        _ => 3,
    }
}

/// Bind `bound` from binding `first` on.
pub(crate) fn bind(c: &mut CommandBuffer, first: usize, bound: &[Bound]) {
    let Some(slots) = c.state.xfb.bound.get_mut(first..first + bound.len()) else {
        return c.fail(
            VK_ERROR_UNKNOWN,
            "transform feedback binding past the limit",
        );
    };
    slots.copy_from_slice(bound);
}

fn claimed(state: u64, binding: u64) -> u64 {
    state + 8 * binding + 4
}

fn written(state: u64, binding: u64) -> u64 {
    state + 8 * XFB_BUFFERS as u64 + 4 * binding
}

/// Make transform feedback active, each binding in `resumed` starting at
/// the place its counter, at the address given, holds.
pub(crate) fn begin(c: &mut CommandBuffer, resumed: &[(u64, u64)]) {
    let Some(state) = state_block(c) else { return };
    let ips = c.device().shared.props.ips;
    // The card's ordered ids are reset only while the geometry engine is
    // idle (radv's `radv_init_streamout_state`); the block and the counters
    // meet the shader's atomics in the l2.
    c.emit(|p| {
        p.graphics_barrier()?;
        p.write_data(state, &[0; STATE_BYTES as usize / 4], true)?;
        for &(binding, va) in resumed {
            p.dma_data(claimed(state, binding), va, 4, false, true)?;
            p.dma_data(written(state, binding), va, 4, false, true)?;
        }
        set_regs(p, &ips, UCONFIG, r::GE_GS_ORDERED_ID_BASE, &[0])
    });
    c.state.xfb.active = Some(state);
}

/// A state block for this command buffer's transform feedback, zeroed
/// when it runs.
fn state_block(c: &mut CommandBuffer) -> Option<u64> {
    match c.upload(STATE_BYTES + STATE_ALIGN) {
        Ok((va, _)) => Some(va.next_multiple_of(STATE_ALIGN)),
        Err(r) => {
            c.fail(r, "no memory for a transform feedback state block");
            None
        }
    }
}

/// Make transform feedback inactive, writing each binding's place to its
/// counter in `saved`, at the address given.
pub(crate) fn end(c: &mut CommandBuffer, saved: &[(u64, u64)]) {
    let Some(state) = c.state.xfb.active.take() else {
        return c.fail(
            VK_ERROR_UNKNOWN,
            "ending transform feedback that is not active",
        );
    };
    c.emit(|p| {
        p.graphics_barrier()?;
        for &(binding, va) in saved {
            p.dma_data(va, written(state, binding), 4, false, true)?;
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;

    /// Buffer 1 bound at 0x12_0000_1000 with 96 bytes: its descriptor
    /// holds them while active and none otherwise; the state block's
    /// address and a triangle's three vertices follow the descriptors.
    #[test]
    fn a_draw_reads_its_buffers_and_state_block() {
        let mut x = Xfb::default();
        x.bound[1] = Bound {
            va: 0x12_0000_1000,
            bytes: 96,
        };
        let idle = table(&x, VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST);
        assert_eq!(idle[4..8], raw_buffer(0x12_0000_1000, 0));
        assert_eq!(idle[16..19], [0, 0, 3]);
        x.active = Some(0x34_5678_9ac0);
        let t = table(&x, VK_PRIMITIVE_TOPOLOGY_LINE_STRIP);
        assert_eq!(t[4..8], raw_buffer(0x12_0000_1000, 96));
        assert_eq!(t[..4], raw_buffer(0, 0));
        assert_eq!(t[16..], [0x5678_9ac0, 0x34, 2, 0]);
    }
}
