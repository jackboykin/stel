//! What the block is told of av1, in the spec's terms.

use stel_codec::av1::cdf_defs as cdf;

use super::vcn;

/// The four default frame contexts, one for each coefficient context of
/// the spec (8.3.2, `get_qctx`), as the block keeps them at the start of a
/// session's codec context: each spec CDF `{c, …, 32768, 0}` in its slot as
/// `{32768 - c, …, 0, 0}`, zeros after it. The block reads one of these for
/// a frame with no primary reference frame, and picks it itself by the
/// frame's `base_q_idx`.
pub fn default_contexts() -> Vec<u8> {
    let mut out = vec![0; 4 * vcn::AV1_FRAME_CONTEXT_BYTES];
    let (contexts, _) = out.as_chunks_mut::<{ vcn::AV1_FRAME_CONTEXT_BYTES }>();
    for (q, context) in contexts.iter_mut().enumerate() {
        default_context(q, context);
    }
    out
}

/// Where the block keeps a CDF the spec has no default for, it is the
/// uniform CDF of so many symbols, as libaom fills it. The spec never
/// decodes a symbol with one.
fn default_context(q: usize, c: &mut [u8]) {
    let one = |(at, bytes): (usize, usize)| (at, bytes, 1);
    fill(
        c,
        vcn::AV1_CDF_TXB_SKIP_CDF,
        spec(&cdf::DEFAULT_TXB_SKIP_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_EXTRA_CDF,
        spec(&cdf::DEFAULT_EOB_EXTRA_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_DC_SIGN_CDF,
        spec(&cdf::DEFAULT_DC_SIGN_CDF[q]),
    );
    fill(c, vcn::AV1_CDF_NEWMV_CDF, spec(&cdf::DEFAULT_NEW_MV_CDF));
    fill(c, vcn::AV1_CDF_ZEROMV_CDF, spec(&cdf::DEFAULT_ZERO_MV_CDF));
    fill(c, vcn::AV1_CDF_REFMV_CDF, spec(&cdf::DEFAULT_REF_MV_CDF));
    fill(c, vcn::AV1_CDF_DRL_CDF, spec(&cdf::DEFAULT_DRL_MODE_CDF));
    fill(
        c,
        vcn::AV1_CDF_COMPOUND_TYPE_CDF,
        spec(&cdf::DEFAULT_COMPOUND_TYPE_CDF),
    );
    // The block keeps a context for 8x8 blocks, which never take interintra.
    let interintra = uniform(2, 1).chain(spec(&cdf::DEFAULT_INTER_INTRA_CDF));
    fill(c, vcn::AV1_CDF_INTERINTRA_CDF, interintra);
    fill(
        c,
        vcn::AV1_CDF_WEDGE_INTERINTRA_CDF,
        spec(&cdf::DEFAULT_WEDGE_INTER_INTRA_CDF),
    );
    fill(c, vcn::AV1_CDF_OBMC_CDF, spec(&cdf::DEFAULT_USE_OBMC_CDF));
    fill(
        c,
        vcn::AV1_CDF_COMP_INTER_CDF,
        spec(&cdf::DEFAULT_COMP_MODE_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_SINGLE_REF_CDF,
        spec(&cdf::DEFAULT_SINGLE_REF_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COMP_REF_TYPE_CDF,
        spec(&cdf::DEFAULT_COMP_REF_TYPE_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_UNI_COMP_REF_CDF,
        spec(&cdf::DEFAULT_UNI_COMP_REF_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COMP_REF_CDF,
        spec(&cdf::DEFAULT_COMP_REF_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COMP_BWDREF_CDF,
        spec(&cdf::DEFAULT_COMP_BWD_REF_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_TXFM_PARTITION_CDF,
        spec(&cdf::DEFAULT_TXFM_SPLIT_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_SKIP_MODE_CDFS,
        spec(&cdf::DEFAULT_SKIP_MODE_CDF),
    );
    fill(c, vcn::AV1_CDF_SKIP_CDFS, spec(&cdf::DEFAULT_SKIP_CDF));
    fill(
        c,
        vcn::AV1_CDF_INTRA_INTER_CDF,
        spec(&cdf::DEFAULT_IS_INTER_CDF),
    );
    let palette_y_mode = spec(&cdf::DEFAULT_PALETTE_Y_MODE_CDF).chain(empty(6));
    fill(c, vcn::AV1_CDF_PALETTE_Y_MODE_CDF, palette_y_mode);
    fill(
        c,
        vcn::AV1_CDF_PALETTE_UV_MODE_CDF,
        spec(&cdf::DEFAULT_PALETTE_UV_MODE_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_FILTER_INTRA_CDFS,
        spec(&cdf::DEFAULT_FILTER_INTRA_CDF),
    );
    fill(
        c,
        one(vcn::AV1_CDF_WIENER_RESTORE_CDF),
        spec(&cdf::DEFAULT_USE_WIENER_CDF),
    );
    fill(
        c,
        one(vcn::AV1_CDF_SGRPROJ_RESTORE_CDF),
        spec(&cdf::DEFAULT_USE_SGRPROJ_CDF),
    );
    fill(
        c,
        one(vcn::AV1_CDF_INTRABC_CDF),
        spec(&cdf::DEFAULT_INTRABC_CDF),
    );
    // Motion vectors and intrabc's displacements (`MvCtx` 0 and 1) start alike.
    for (comp, [sign, class0_hp, hp, class0, bits, class0_fp, fp, classes]) in [
        (
            0,
            [
                one(vcn::AV1_CDF_NMVC_0_SIGN_CDF),
                one(vcn::AV1_CDF_NMVC_0_CLASS0_HP_CDF),
                one(vcn::AV1_CDF_NMVC_0_HP_CDF),
                one(vcn::AV1_CDF_NMVC_0_CLASS0_CDF),
                vcn::AV1_CDF_NMVC_0_BITS_CDF,
                vcn::AV1_CDF_NMVC_0_CLASS0_FP_CDF,
                one(vcn::AV1_CDF_NMVC_0_FP_CDF),
                one(vcn::AV1_CDF_NMVC_0_CLASSES_CDF),
            ],
        ),
        (
            1,
            [
                one(vcn::AV1_CDF_NMVC_1_SIGN_CDF),
                one(vcn::AV1_CDF_NMVC_1_CLASS0_HP_CDF),
                one(vcn::AV1_CDF_NMVC_1_HP_CDF),
                one(vcn::AV1_CDF_NMVC_1_CLASS0_CDF),
                vcn::AV1_CDF_NMVC_1_BITS_CDF,
                vcn::AV1_CDF_NMVC_1_CLASS0_FP_CDF,
                one(vcn::AV1_CDF_NMVC_1_FP_CDF),
                one(vcn::AV1_CDF_NMVC_1_CLASSES_CDF),
            ],
        ),
        (
            0,
            [
                one(vcn::AV1_CDF_NDVC_0_SIGN_CDF),
                one(vcn::AV1_CDF_NDVC_0_CLASS0_HP_CDF),
                one(vcn::AV1_CDF_NDVC_0_HP_CDF),
                one(vcn::AV1_CDF_NDVC_0_CLASS0_CDF),
                vcn::AV1_CDF_NDVC_0_BITS_CDF,
                vcn::AV1_CDF_NDVC_0_CLASS0_FP_CDF,
                one(vcn::AV1_CDF_NDVC_0_FP_CDF),
                one(vcn::AV1_CDF_NDVC_0_CLASSES_CDF),
            ],
        ),
        (
            1,
            [
                one(vcn::AV1_CDF_NDVC_1_SIGN_CDF),
                one(vcn::AV1_CDF_NDVC_1_CLASS0_HP_CDF),
                one(vcn::AV1_CDF_NDVC_1_HP_CDF),
                one(vcn::AV1_CDF_NDVC_1_CLASS0_CDF),
                vcn::AV1_CDF_NDVC_1_BITS_CDF,
                vcn::AV1_CDF_NDVC_1_CLASS0_FP_CDF,
                one(vcn::AV1_CDF_NDVC_1_FP_CDF),
                one(vcn::AV1_CDF_NDVC_1_CLASSES_CDF),
            ],
        ),
    ] {
        fill(c, sign, spec(&cdf::DEFAULT_MV_SIGN_CDF));
        fill(c, class0_hp, spec(&cdf::DEFAULT_MV_CLASS0_HP_CDF));
        fill(c, hp, spec(&cdf::DEFAULT_MV_HP_CDF));
        fill(c, class0, spec(&cdf::DEFAULT_MV_CLASS0_BIT_CDF));
        fill(c, bits, spec(&cdf::DEFAULT_MV_BIT_CDF));
        fill(c, class0_fp, spec(&cdf::DEFAULT_MV_CLASS0_FR_CDF[comp]));
        fill(c, fp, spec(&cdf::DEFAULT_MV_FR_CDF[comp]));
        fill(c, classes, spec(&cdf::DEFAULT_MV_CLASS_CDF[comp]));
    }
    fill(
        c,
        one(vcn::AV1_CDF_NMVC_JOINTS_CDF),
        spec(&cdf::DEFAULT_MV_JOINT_CDF),
    );
    fill(
        c,
        one(vcn::AV1_CDF_NDVC_JOINTS_CDF),
        spec(&cdf::DEFAULT_MV_JOINT_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_PRED_CDF,
        spec(&cdf::DEFAULT_SEGMENT_ID_PREDICTED_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COMPOUND_INDEX_CDF,
        spec(&cdf::DEFAULT_COMPOUND_IDX_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COMP_GROUP_IDX_CDF,
        spec(&cdf::DEFAULT_COMP_GROUP_IDX_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_COEFF_BASE_EOB_CDF,
        spec(&cdf::DEFAULT_COEFF_BASE_EOB_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_MOTION_MODE_CDF,
        spec(&cdf::DEFAULT_MOTION_MODE_CDF),
    );
    fill(
        c,
        one(vcn::AV1_CDF_SWITCHABLE_RESTORE_CDF),
        spec(&cdf::DEFAULT_RESTORATION_TYPE_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_SWITCHABLE_INTERP_CDF,
        spec(&cdf::DEFAULT_INTERP_FILTER_CDF),
    );
    let tx_size = spec(&cdf::DEFAULT_TX_8X8_CDF)
        .chain(spec(&cdf::DEFAULT_TX_16X16_CDF))
        .chain(spec(&cdf::DEFAULT_TX_32X32_CDF))
        .chain(spec(&cdf::DEFAULT_TX_64X64_CDF));
    fill(c, vcn::AV1_CDF_TX_SIZE_CDF, tx_size);
    fill(
        c,
        vcn::AV1_CDF_COEFF_BASE_CDF,
        spec(&cdf::DEFAULT_COEFF_BASE_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_COEFF_BR_CDF,
        spec(&cdf::DEFAULT_COEFF_BR_CDF[q]),
    );
    let interintra_mode = uniform(4, 1).chain(spec(&cdf::DEFAULT_INTER_INTRA_MODE_CDF));
    fill(c, vcn::AV1_CDF_INTERINTRA_MODE_CDF, interintra_mode);
    fill(
        c,
        one(vcn::AV1_CDF_DELTA_Q_CDF),
        spec(&cdf::DEFAULT_DELTA_Q_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_DELTA_LF_MULTI_CDF,
        spec(&[cdf::DEFAULT_DELTA_LF_CDF; 4]),
    );
    fill(
        c,
        one(vcn::AV1_CDF_DELTA_LF_CDF),
        spec(&cdf::DEFAULT_DELTA_LF_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_FLAG_CDF16,
        spec(&cdf::DEFAULT_EOB_PT_16_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_FLAG_CDF32,
        spec(&cdf::DEFAULT_EOB_PT_32_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_FLAG_CDF64,
        spec(&cdf::DEFAULT_EOB_PT_64_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_FLAG_CDF128,
        spec(&cdf::DEFAULT_EOB_PT_128_CDF[q]),
    );
    fill(
        c,
        vcn::AV1_CDF_EOB_FLAG_CDF256,
        spec(&cdf::DEFAULT_EOB_PT_256_CDF[q]),
    );
    // The spec's largest transforms have one context to a plane; the block
    // keeps two, as it does for the smaller.
    let [luma, chroma] = &cdf::DEFAULT_EOB_PT_512_CDF[q];
    let eob_512 = spec(luma)
        .chain(uniform(10, 1))
        .chain(spec(chroma))
        .chain(uniform(10, 1));
    fill(c, vcn::AV1_CDF_EOB_FLAG_CDF512, eob_512);
    let [luma, chroma] = &cdf::DEFAULT_EOB_PT_1024_CDF[q];
    let eob_1024 = spec(luma)
        .chain(uniform(11, 1))
        .chain(spec(chroma))
        .chain(uniform(11, 1));
    fill(c, vcn::AV1_CDF_EOB_FLAG_CDF1024, eob_1024);
    fill(
        c,
        one(vcn::AV1_CDF_FILTER_INTRA_MODE_CDF),
        spec(&cdf::DEFAULT_FILTER_INTRA_MODE_CDF),
    );
    let palette_y_size = spec(&cdf::DEFAULT_PALETTE_Y_SIZE_CDF).chain(empty(2));
    fill(c, vcn::AV1_CDF_PALETTE_Y_SIZE_CDF, palette_y_size);
    let palette_uv_size = spec(&cdf::DEFAULT_PALETTE_UV_SIZE_CDF).chain(empty(2));
    fill(c, vcn::AV1_CDF_PALETTE_UV_SIZE_CDF, palette_uv_size);
    fill(
        c,
        vcn::AV1_CDF_ANGLE_DELTA_CDF,
        spec(&cdf::DEFAULT_ANGLE_DELTA_CDF),
    );
    fill(
        c,
        vcn::AV1_CDF_INTER_COMPOUND_MODE_CDF,
        spec(&cdf::DEFAULT_COMPOUND_MODE_CDF),
    );
    let palette_y_color = spec(&cdf::DEFAULT_PALETTE_SIZE_2_Y_COLOR_CDF)
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_3_Y_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_4_Y_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_5_Y_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_6_Y_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_7_Y_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_8_Y_COLOR_CDF));
    fill(c, vcn::AV1_CDF_PALETTE_Y_COLOR_INDEX_CDF, palette_y_color);
    let palette_uv_color = spec(&cdf::DEFAULT_PALETTE_SIZE_2_UV_COLOR_CDF)
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_3_UV_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_4_UV_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_5_UV_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_6_UV_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_7_UV_COLOR_CDF))
        .chain(spec(&cdf::DEFAULT_PALETTE_SIZE_8_UV_COLOR_CDF));
    fill(c, vcn::AV1_CDF_PALETTE_UV_COLOR_INDEX_CDF, palette_uv_color);
    fill(
        c,
        one(vcn::AV1_CDF_CFL_SIGN_CDF),
        spec(&cdf::DEFAULT_CFL_SIGN_CDF),
    );
    // libaom's segment id tree, which the spec does without.
    fill(c, one(vcn::AV1_CDF_TREE_CDF), uniform(8, 1));
    fill(
        c,
        vcn::AV1_CDF_SPATIAL_PRED_SEG_CDF,
        spec(&cdf::DEFAULT_SEGMENT_ID_CDF),
    );
    let partition = spec(&cdf::DEFAULT_PARTITION_W8_CDF)
        .chain(spec(&cdf::DEFAULT_PARTITION_W16_CDF))
        .chain(spec(&cdf::DEFAULT_PARTITION_W32_CDF))
        .chain(spec(&cdf::DEFAULT_PARTITION_W64_CDF))
        .chain(spec(&cdf::DEFAULT_PARTITION_W128_CDF));
    fill(c, vcn::AV1_CDF_PARTITION_CDF, partition);
    fill(c, vcn::AV1_CDF_Y_MODE_CDF, spec(&cdf::DEFAULT_Y_MODE_CDF));
    fill(
        c,
        vcn::AV1_CDF_KF_Y_CDF,
        spec(&cdf::DEFAULT_INTRA_FRAME_Y_MODE_CDF),
    );
    let uv_mode = spec(&cdf::DEFAULT_UV_MODE_CFL_NOT_ALLOWED_CDF)
        .chain(spec(&cdf::DEFAULT_UV_MODE_CFL_ALLOWED_CDF));
    fill(c, vcn::AV1_CDF_UV_MODE_CDF, uv_mode);
    fill(
        c,
        vcn::AV1_CDF_WEDGE_IDX_CDF,
        spec(&cdf::DEFAULT_WEDGE_INDEX_CDF),
    );
    // The block keeps four transform sizes of each set; the spec, those a
    // set is used at (5.11.48, `get_tx_set`): sets 1 and 2 of intra, of
    // seven and five types, and 1, 2 and 3 of inter, of 16, 12 and 2.
    let intra_tx = spec(&cdf::DEFAULT_INTRA_TX_TYPE_SET1_CDF)
        .chain(uniform(7, 2 * 13))
        .chain(spec(&cdf::DEFAULT_INTRA_TX_TYPE_SET2_CDF))
        .chain(uniform(5, 13));
    fill(c, vcn::AV1_CDF_INTRA_EXT_TX_CDF, intra_tx);
    let inter_tx = spec(&cdf::DEFAULT_INTER_TX_TYPE_SET1_CDF)
        .chain(uniform(16, 2))
        .chain(uniform(12, 2))
        .chain(spec(&cdf::DEFAULT_INTER_TX_TYPE_SET2_CDF))
        .chain(uniform(12, 1))
        .chain(spec(&cdf::DEFAULT_INTER_TX_TYPE_SET3_CDF));
    fill(c, vcn::AV1_CDF_INTER_EXT_TX_CDF, inter_tx);
    fill(
        c,
        vcn::AV1_CDF_CFL_ALPHA_CDF,
        spec(&cdf::DEFAULT_CFL_ALPHA_CDF),
    );
}

#[derive(Clone, Copy)]
enum Cdf<'a> {
    Spec(&'a [u16]),
    Uniform(u16),
    Empty,
}

trait Table {
    fn cdfs(&self) -> impl Iterator<Item = Cdf<'_>>;
}

impl<const N: usize> Table for [u16; N] {
    fn cdfs(&self) -> impl Iterator<Item = Cdf<'_>> {
        core::iter::once(Cdf::Spec(self))
    }
}

impl<T: Table, const N: usize> Table for [T; N] {
    fn cdfs(&self) -> impl Iterator<Item = Cdf<'_>> {
        self.iter().flat_map(T::cdfs)
    }
}

fn spec(table: &impl Table) -> impl Iterator<Item = Cdf<'_>> {
    table.cdfs()
}

fn uniform(symbols: u16, times: usize) -> impl Iterator<Item = Cdf<'static>> {
    core::iter::repeat_n(Cdf::Uniform(symbols), times)
}

fn empty(times: usize) -> impl Iterator<Item = Cdf<'static>> {
    core::iter::repeat_n(Cdf::Empty, times)
}

/// Each of a field's slots of `slot` bytes, from `cdfs`, which fill it.
fn fill<'a>(
    context: &mut [u8],
    (at, slot, count): (usize, usize, usize),
    cdfs: impl Iterator<Item = Cdf<'a>>,
) {
    let mut n = 0;
    for (cdf, to) in cdfs.zip(context[at..at + slot * count].chunks_exact_mut(slot)) {
        n += 1;
        let values = match cdf {
            Cdf::Spec(cdf) => cdf[..cdf.len() - 1].iter().map(|&c| 32768 - c).collect(),
            Cdf::Uniform(n) => {
                let n = u32::from(n);
                (1..=n)
                    .map(|i| (32768 - (32768 * i + n / 2) / n) as u16)
                    .collect()
            }
            Cdf::Empty => Vec::new(),
        };
        assert!(values.len() < slot / 2, "a CDF wider than its slot at {at}");
        for (to, v) in to.as_chunks_mut::<2>().0.iter_mut().zip(values) {
            to.copy_from_slice(&v.to_le_bytes());
        }
    }
    assert_eq!(n, count, "a field at {at} of {count} slots given {n}");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The contexts are mesa's to the byte; the extractor hashes those mesa
    /// writes.
    #[test]
    fn the_default_contexts_are_those_the_block_is_given_elsewhere() {
        let fnv = default_contexts()
            .iter()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, &b| {
                (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
            });
        assert_eq!(fnv, vcn::AV1_DEFAULT_CONTEXTS_FNV);
    }
}
