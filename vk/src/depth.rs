//! Depth and stencil state: what pipelines and the dynamic-state commands
//! set, and the registers it becomes by radv's gfx12 rules
//! (`radv_emit_depth_stencil_state`, `radv_emit_depth_bias_state`).

use stel_core::gc::v12_0_db::DepthTarget;
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::platform::field_set;
use stel_core::reg::Reg;

use super::state_defs::stencil_op;
use super::vk_defs::{
    VK_COMPARE_OP_ALWAYS, VK_COMPARE_OP_NEVER, VK_STENCIL_OP_KEEP, VkCompareOp, VkStencilOp,
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct StencilFace {
    pub fail: VkStencilOp,
    pub pass: VkStencilOp,
    pub depth_fail: VkStencilOp,
    pub compare: VkCompareOp,
    pub compare_mask: u32,
    pub write_mask: u32,
    pub reference: u32,
}

impl Default for StencilFace {
    fn default() -> Self {
        Self {
            fail: VK_STENCIL_OP_KEEP,
            pass: VK_STENCIL_OP_KEEP,
            depth_fail: VK_STENCIL_OP_KEEP,
            compare: VK_COMPARE_OP_NEVER,
            compare_mask: 0,
            write_mask: 0,
            reference: 0,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct DepthStencil {
    pub depth_test: bool,
    pub depth_write: bool,
    pub compare: VkCompareOp,
    pub bounds_test: bool,
    pub bounds: [f32; 2],
    pub stencil_test: bool,
    pub front: StencilFace,
    pub back: StencilFace,
}

impl Default for DepthStencil {
    fn default() -> Self {
        Self {
            depth_test: false,
            depth_write: false,
            compare: VK_COMPARE_OP_NEVER,
            bounds_test: false,
            bounds: [0.0, 1.0],
            stencil_test: false,
            front: StencilFace::default(),
            back: StencilFace::default(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct DepthBias {
    pub constant: f32,
    pub clamp: f32,
    pub slope: f32,
}

/// The depth and stencil test registers for the bound target, or None for
/// a stencil op radv does not translate.
///
/// Vulkan skips the depth test (and the bounds test) without a depth plane
/// and the stencil test without a stencil plane; with its test off a plane
/// is not written and the test passes. `DB_DEPTH_CONTROL.ZFUNC` and the
/// stencil functions take `VkCompareOp` as it is (radv; the hardware's
/// `CompareFrag` counts the same, which a test checks). Mesa goes on to
/// rewrite state whose result cannot differ (an equal test writes nothing,
/// and the like); that saves bandwidth, not correctness, and is not done.
pub(crate) fn depth_regs(ds: &DepthStencil, t: Option<&DepthTarget>) -> Option<[(Reg, u32); 8]> {
    let has_depth = t.is_some_and(|t| t.format != e::Z_INVALID);
    let has_stencil = t.is_some_and(|t| t.stencil);
    let depth = has_depth && ds.depth_test;
    let stencil = has_stencil && ds.stencil_test;
    let bounds = has_depth && ds.bounds_test;
    let always = |on: bool, op| if on { op } else { VK_COMPARE_OP_ALWAYS };

    let mut c = field_set(0, r::DB_DEPTH_CONTROL_Z_ENABLE, depth as u32);
    c = field_set(
        c,
        r::DB_DEPTH_CONTROL_Z_WRITE_ENABLE,
        (depth && ds.depth_write) as u32,
    );
    c = field_set(
        c,
        r::DB_DEPTH_CONTROL_ZFUNC,
        always(depth, ds.compare) as u32,
    );
    c = field_set(c, r::DB_DEPTH_CONTROL_DEPTH_BOUNDS_ENABLE, bounds as u32);
    c = field_set(c, r::DB_DEPTH_CONTROL_STENCIL_ENABLE, stencil as u32);
    c = field_set(c, r::DB_DEPTH_CONTROL_BACKFACE_ENABLE, stencil as u32);
    c = field_set(
        c,
        r::DB_DEPTH_CONTROL_STENCILFUNC,
        always(stencil, ds.front.compare) as u32,
    );
    c = field_set(
        c,
        r::DB_DEPTH_CONTROL_STENCILFUNC_BF,
        always(stencil, ds.back.compare) as u32,
    );

    let (f, b) = (&ds.front, &ds.back);
    let mut s = field_set(0, r::DB_STENCIL_CONTROL_STENCILFAIL, stencil_op(f.fail)?);
    s = field_set(s, r::DB_STENCIL_CONTROL_STENCILZPASS, stencil_op(f.pass)?);
    s = field_set(
        s,
        r::DB_STENCIL_CONTROL_STENCILZFAIL,
        stencil_op(f.depth_fail)?,
    );
    s = field_set(s, r::DB_STENCIL_CONTROL_STENCILFAIL_BF, stencil_op(b.fail)?);
    s = field_set(
        s,
        r::DB_STENCIL_CONTROL_STENCILZPASS_BF,
        stencil_op(b.pass)?,
    );
    s = field_set(
        s,
        r::DB_STENCIL_CONTROL_STENCILZFAIL_BF,
        stencil_op(b.depth_fail)?,
    );
    let pair = |lo, hi, front: u32, back: u32| field_set(field_set(0, lo, front), hi, back);
    // gfx12 hardware bug (radv's has_db_force_stencil_valid_bug).
    let force_valid = t.is_some_and(|t| t.samples > 1)
        && stencil
        && (f.pass != f.depth_fail || b.pass != b.depth_fail);
    let mut render_override = field_set(0, r::DB_RENDER_OVERRIDE_FORCE_STENCIL_READ, 1);
    render_override = field_set(
        render_override,
        r::DB_RENDER_OVERRIDE_FORCE_STENCIL_VALID,
        force_valid as u32,
    );
    Some([
        (r::DB_RENDER_OVERRIDE, render_override),
        (r::DB_DEPTH_CONTROL, c),
        (r::DB_STENCIL_CONTROL, s),
        (
            r::DB_STENCIL_REF,
            pair(
                r::DB_STENCIL_REF_TESTVAL,
                r::DB_STENCIL_REF_TESTVAL_BF,
                f.reference & 0xff,
                b.reference & 0xff,
            ),
        ),
        (
            r::DB_STENCIL_READ_MASK,
            pair(
                r::DB_STENCIL_READ_MASK_TESTMASK,
                r::DB_STENCIL_READ_MASK_TESTMASK_BF,
                f.compare_mask & 0xff,
                b.compare_mask & 0xff,
            ),
        ),
        (
            r::DB_STENCIL_WRITE_MASK,
            pair(
                r::DB_STENCIL_WRITE_MASK_WRITEMASK,
                r::DB_STENCIL_WRITE_MASK_WRITEMASK_BF,
                f.write_mask & 0xff,
                b.write_mask & 0xff,
            ),
        ),
        (r::DB_DEPTH_BOUNDS_MIN, ds.bounds[0].to_bits()),
        (r::DB_DEPTH_BOUNDS_MAX, ds.bounds[1].to_bits()),
    ])
}

/// The depth bias registers: clamp, front and back scale and offset as one
/// run from `PA_SU_POLY_OFFSET_CLAMP` (the slope is in sixteenths), then
/// `PA_SU_POLY_OFFSET_DB_FMT_CNTL`, how the bias reads the target's depth
/// format: unorm16 counts 16 bits, float32 23 bits of mantissa.
pub(crate) fn bias_regs(b: &DepthBias, t: Option<&DepthTarget>) -> ([u32; 5], u32) {
    let slope = (b.slope * 16.0).to_bits();
    let fmt = match t.map(|t| t.format) {
        Some(e::Z_16) => field_set(
            0,
            r::PA_SU_POLY_OFFSET_DB_FMT_CNTL_POLY_OFFSET_NEG_NUM_DB_BITS,
            (-16i8) as u8 as u32,
        ),
        Some(e::Z_32_FLOAT) => field_set(
            field_set(
                0,
                r::PA_SU_POLY_OFFSET_DB_FMT_CNTL_POLY_OFFSET_NEG_NUM_DB_BITS,
                (-23i8) as u8 as u32,
            ),
            r::PA_SU_POLY_OFFSET_DB_FMT_CNTL_POLY_OFFSET_DB_IS_FLOAT_FMT,
            1,
        ),
        _ => 0,
    };
    let offset = b.constant.to_bits();
    ([b.clamp.to_bits(), slope, offset, slope, offset], fmt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vk_defs::{
        VK_COMPARE_OP_EQUAL, VK_COMPARE_OP_GREATER, VK_COMPARE_OP_GREATER_OR_EQUAL,
        VK_COMPARE_OP_LESS, VK_COMPARE_OP_LESS_OR_EQUAL, VK_COMPARE_OP_NOT_EQUAL,
    };

    /// `VkCompareOp` counts as the hardware's `CompareFrag` does (mesa's
    /// register database), which is why it is written as it is.
    #[test]
    fn compare_ops_count_as_the_hardware_does() {
        let vk = [
            VK_COMPARE_OP_NEVER,
            VK_COMPARE_OP_LESS,
            VK_COMPARE_OP_EQUAL,
            VK_COMPARE_OP_LESS_OR_EQUAL,
            VK_COMPARE_OP_GREATER,
            VK_COMPARE_OP_NOT_EQUAL,
            VK_COMPARE_OP_GREATER_OR_EQUAL,
            VK_COMPARE_OP_ALWAYS,
        ];
        let hw = [
            e::FRAG_NEVER,
            e::FRAG_LESS,
            e::FRAG_EQUAL,
            e::FRAG_LEQUAL,
            e::FRAG_GREATER,
            e::FRAG_NOTEQUAL,
            e::FRAG_GEQUAL,
            e::FRAG_ALWAYS,
        ];
        assert_eq!(vk.map(|c| c as u32), hw);
    }

    #[test]
    fn msaa_stencil_with_differing_zpass_zfail_forces_stencil_valid() {
        use crate::vk_defs::VK_STENCIL_OP_INCREMENT_AND_WRAP;
        let target = |samples| DepthTarget {
            format: e::Z_32_FLOAT,
            stencil: true,
            width: 64,
            height: 64,
            samples,
            levels: 1,
            level: 0,
            first_layer: 0,
            last_layer: 0,
            va: 0,
            stencil_va: 0,
            depth_read_only: false,
            stencil_read_only: false,
        };
        let mut ds = DepthStencil {
            stencil_test: true,
            front: StencilFace {
                pass: VK_STENCIL_OP_INCREMENT_AND_WRAP,
                depth_fail: VK_STENCIL_OP_KEEP,
                ..StencilFace::default()
            },
            ..DepthStencil::default()
        };
        let ov = |ds: &DepthStencil, samples| depth_regs(ds, Some(&target(samples))).unwrap()[0].1;
        assert_eq!(ov(&ds, 1), 0x0000_1000);
        assert_eq!(ov(&ds, 4), 0x4000_1000);
        assert_eq!(ov(&ds, 8), 0x4000_1000);
        ds.front.depth_fail = VK_STENCIL_OP_INCREMENT_AND_WRAP;
        assert_eq!(ov(&ds, 8), 0x0000_1000);
        ds.back.pass = VK_STENCIL_OP_INCREMENT_AND_WRAP;
        assert_eq!(ov(&ds, 8), 0x4000_1000);
        ds.stencil_test = false;
        assert_eq!(ov(&ds, 8), 0x0000_1000);
    }
}
