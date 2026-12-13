use stel_codec::av1::{cdf_defs as cdf, grain_tables};
use stel_codec_std::av1 as std_av1;

use super::{Buffers, Codec, Layout, Package, Session, elements, put, vcn};
use crate::vk_defs::{
    STD_VIDEO_AV1_FRAME_TYPE_INTRA_ONLY, STD_VIDEO_AV1_NUM_REF_FRAMES,
    STD_VIDEO_AV1_REFS_PER_FRAME, StdVideoAV1CDEF, StdVideoAV1ColorConfig, StdVideoAV1FilmGrain,
    StdVideoAV1GlobalMotion, StdVideoAV1LoopFilter, StdVideoAV1LoopRestoration,
    StdVideoAV1Quantization, StdVideoAV1Segmentation, StdVideoAV1SequenceHeader,
    StdVideoAV1TileInfo, StdVideoDecodeAV1PictureInfo,
};

pub const SLOTS: u32 = STD_VIDEO_AV1_NUM_REF_FRAMES + 1;
const NO_SLOT: u32 = 0x7f;

#[derive(Clone, Copy, Debug)]
pub struct Reference {
    pub slot: u8,
    pub va: u64,
}

#[derive(Clone, Copy)]
pub struct Frame<'a> {
    pub info: &'a StdVideoDecodeAV1PictureInfo,
    pub tile_info: &'a StdVideoAV1TileInfo,
    pub tile_sbs: (&'a [u16], &'a [u16]),
    pub quantization: &'a StdVideoAV1Quantization,
    pub segmentation: Option<&'a StdVideoAV1Segmentation>,
    pub loop_filter: &'a StdVideoAV1LoopFilter,
    pub cdef: Option<&'a StdVideoAV1CDEF>,
    pub restoration: Option<&'a StdVideoAV1LoopRestoration>,
    pub global_motion: Option<&'a StdVideoAV1GlobalMotion>,
    pub film_grain: Option<&'a StdVideoAV1FilmGrain>,
    pub tiles: (&'a [u32], &'a [u32]),
}

pub struct Picture<'a> {
    pub sequence: &'a StdVideoAV1SequenceHeader,
    pub color: &'a StdVideoAV1ColorConfig,
    pub frame: Frame<'a>,
    /// `UpscaledWidth` and `FrameHeight`.
    pub extent: (u32, u32),
    /// The slot the frame is decoded into, and whether it is kept there.
    pub slot: (u8, bool),
    pub names: [Option<u8>; STD_VIDEO_AV1_REFS_PER_FRAME as usize],
    pub refs: &'a [Reference],
}

impl Picture<'_> {
    const fn superblock_shift(&self) -> u32 {
        if self.sequence.flags.use_128x128_superblock() {
            5
        } else {
            4
        }
    }

    const fn frame_width(&self) -> u32 {
        let denom = self.superres_denom();
        (self.extent.0 * 8 + denom / 2) / denom
    }

    const fn superres_denom(&self) -> u32 {
        if self.frame.info.flags.use_superres() {
            self.frame.info.coded_denom as u32 + 9
        } else {
            8
        }
    }

    const fn order_hint_bits(&self) -> u32 {
        if self.sequence.flags.enable_order_hint() {
            self.sequence.order_hint_bits_minus_1 as u32 + 1
        } else {
            0
        }
    }

    fn sign_bias(&self, name: usize) -> bool {
        let bits = self.order_hint_bits();
        if bits == 0 {
            return false;
        }
        let diff =
            i32::from(self.frame.info.OrderHints[name]) - i32::from(self.frame.info.OrderHint);
        let m = 1 << (bits - 1);
        (diff & (m - 1)) - (diff & m) > 0
    }

    fn tile_starts(&self) -> [Vec<u32>; 2] {
        let shift = self.superblock_shift();
        let mi = |samples: u32| 2 * samples.div_ceil(8);
        let sbs = |samples: u32| mi(samples).div_ceil(1 << shift);
        let t = self.frame.tile_info;
        struct TileAxis<'a> {
            whole: u32,
            count: u32,
            sizes: &'a [u16],
        }
        let axes = [
            TileAxis {
                whole: sbs(self.frame_width()),
                count: u32::from(t.TileCols),
                sizes: self.frame.tile_sbs.0,
            },
            TileAxis {
                whole: sbs(self.extent.1),
                count: u32::from(t.TileRows),
                sizes: self.frame.tile_sbs.1,
            },
        ];
        axes.map(|axis| {
            let TileAxis {
                whole,
                count,
                sizes,
            } = axis;
            if t.flags.uniform_tile_spacing_flag() {
                // The spacing the log2 of `count` tiles gives; any log2 that
                // gives `count` tiles gives this spacing.
                let size = (0..=6)
                    .map(|log2| whole.div_ceil(1 << log2))
                    .find(|&size| whole.div_ceil(size) == count)
                    .unwrap_or(whole);
                (0..count).map(|i| i * size).chain([whole]).collect()
            } else {
                let sizes = sizes.iter().take(count as usize);
                let ends = sizes.scan(0, |at, &size| {
                    *at += u32::from(size) + 1;
                    Some(*at)
                });
                [0].into_iter().chain(ends).collect()
            }
        })
    }
}

pub fn decode(
    session: &Session,
    at: &Buffers,
    (dpb, layout): (&Layout, &Layout),
    picture: &Picture<'_>,
    message: &mut [u8],
) -> Package {
    let p = picture;
    let (slot, kept) = p.slot;
    // The block names every slot but the frame's, those referred to first,
    // and pairs each with its picture's address; one it does not read is
    // given the frame's own.
    let referred: Vec<u8> = p.refs.iter().map(|r| r.slot).collect();
    let rest = (0..SLOTS as u8).filter(|s| *s != slot && !referred.contains(s));
    let ids: Vec<u8> = referred.iter().copied().chain(rest).collect();
    let addresses = ids.iter().map(|&id| {
        let found = p.refs.iter().find(|r| r.slot == id);
        found.map_or(at.setup, |r| r.va)
    });
    let package = super::decode(
        session,
        at,
        message,
        p.extent,
        (dpb, layout),
        addresses,
        SLOTS - 1,
    );

    let a = super::CODEC_AT;
    let f = p.frame.info.flags;
    let q = p.frame.quantization;
    let seq = p.sequence.flags;
    let header_flags = [
        // Vulkan does not say whether a frame is shown; the block puts out
        // every frame it decodes.
        (true, vcn::RDECODE_FRAME_HDR_INFO_AV1_SHOW_FRAME_SHIFT),
        (
            f.disable_cdf_update(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_DISABLE_CDF_UPDATE_SHIFT,
        ),
        (
            !f.disable_frame_end_update_cdf(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_REFRESH_FRAME_CONTEXT_SHIFT,
        ),
        (
            p.frame.info.frame_type == STD_VIDEO_AV1_FRAME_TYPE_INTRA_ONLY,
            vcn::RDECODE_FRAME_HDR_INFO_AV1_INTRA_ONLY_SHIFT,
        ),
        (
            f.allow_intrabc(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ALLOW_INTRABC_SHIFT,
        ),
        (
            f.allow_high_precision_mv(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ALLOW_HIGH_PRECISION_MV_SHIFT,
        ),
        (
            p.color.flags.mono_chrome(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_MONOCHROME_SHIFT,
        ),
        (
            f.skip_mode_present(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SKIP_MODE_FLAG_SHIFT,
        ),
        (
            q.flags.using_qmatrix(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_USING_QMATRIX_SHIFT,
        ),
        (
            seq.enable_filter_intra(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_FILTER_INTRA_SHIFT,
        ),
        (
            seq.enable_intra_edge_filter(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_INTRA_EDGE_FILTER_SHIFT,
        ),
        (
            seq.enable_interintra_compound(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_INTERINTRA_COMPOUND_SHIFT,
        ),
        (
            seq.enable_masked_compound(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_MASKED_COMPOUND_SHIFT,
        ),
        (
            f.allow_warped_motion(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ALLOW_WARPED_MOTION_SHIFT,
        ),
        (
            seq.enable_dual_filter(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_DUAL_FILTER_SHIFT,
        ),
        (
            seq.enable_order_hint(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_ORDER_HINT_SHIFT,
        ),
        (
            seq.enable_jnt_comp(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ENABLE_JNT_COMP_SHIFT,
        ),
        (
            f.use_ref_frame_mvs(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ALLOW_REF_FRAME_MVS_SHIFT,
        ),
        (
            f.allow_screen_content_tools(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_ALLOW_SCREEN_CONTENT_TOOLS_SHIFT,
        ),
        (
            f.force_integer_mv(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_CUR_FRAME_FORCE_INTEGER_MV_SHIFT,
        ),
        (
            p.frame.loop_filter.flags.loop_filter_delta_enabled(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_MODE_REF_DELTA_ENABLED_SHIFT,
        ),
        (
            p.frame.loop_filter.flags.loop_filter_delta_update(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_MODE_REF_DELTA_UPDATE_SHIFT,
        ),
        (
            f.delta_q_present(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_DELTA_Q_PRESENT_FLAG_SHIFT,
        ),
        (
            f.delta_lf_present(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_DELTA_LF_PRESENT_FLAG_SHIFT,
        ),
        (
            f.reduced_tx_set(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_REDUCED_TX_SET_USED_SHIFT,
        ),
        (
            f.segmentation_enabled(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SEGMENTATION_ENABLED_SHIFT,
        ),
        (
            f.segmentation_update_map(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SEGMENTATION_UPDATE_MAP_SHIFT,
        ),
        (
            f.segmentation_temporal_update(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SEGMENTATION_TEMPORAL_UPDATE_SHIFT,
        ),
        (
            f.delta_lf_multi(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_DELTA_LF_MULTI_SHIFT,
        ),
        // The bit mesa names a switchable skip mode, and sets so.
        (
            f.is_motion_mode_switchable(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SWITCHABLE_SKIP_MODE_SHIFT,
        ),
        (
            !kept,
            vcn::RDECODE_FRAME_HDR_INFO_AV1_SKIP_REFERENCE_UPDATE_SHIFT,
        ),
        (
            !seq.enable_ref_frame_mvs(),
            vcn::RDECODE_FRAME_HDR_INFO_AV1_DISABLE_REF_FRAME_MVS_SHIFT,
        ),
    ];
    let lf = p.frame.loop_filter;
    let bit_depth = u32::from(p.color.BitDepth) - 8;
    for (field, value) in [
        (
            vcn::AV1_FRAME_HEADER_FLAGS,
            header_flags
                .iter()
                .fold(0, |f, &(on, s)| f | u32::from(on) << s),
        ),
        (vcn::AV1_FRAME_OFFSET, p.frame.info.OrderHint.into()),
        (vcn::AV1_PROFILE, p.sequence.seq_profile as u32),
        (vcn::AV1_FRAME_TYPE, p.frame.info.frame_type as u32),
        (
            vcn::AV1_PRIMARY_REF_FRAME,
            p.frame.info.primary_ref_frame.into(),
        ),
        (vcn::AV1_CURR_PIC_IDX, slot.into()),
        (vcn::AV1_SB_SIZE, seq.use_128x128_superblock().into()),
        (
            vcn::AV1_INTERP_FILTER,
            p.frame.info.interpolation_filter as u32,
        ),
        (vcn::AV1_FILTER_LEVEL_U, lf.loop_filter_level[2].into()),
        (vcn::AV1_FILTER_LEVEL_V, lf.loop_filter_level[3].into()),
        (vcn::AV1_SHARPNESS_LEVEL, lf.loop_filter_sharpness.into()),
        (vcn::AV1_BASE_QINDEX, q.base_q_idx.into()),
        (vcn::AV1_Y_DC_DELTA_Q, q.DeltaQYDc as u32),
        (vcn::AV1_U_DC_DELTA_Q, q.DeltaQUDc as u32),
        (vcn::AV1_V_DC_DELTA_Q, q.DeltaQVDc as u32),
        (vcn::AV1_U_AC_DELTA_Q, q.DeltaQUAc as u32),
        (vcn::AV1_V_AC_DELTA_Q, q.DeltaQVAc as u32),
        (vcn::AV1_DELTA_Q_RES, 1 << p.frame.info.delta_q_res),
        (vcn::AV1_DELTA_LF_RES, 1 << p.frame.info.delta_lf_res),
        (vcn::AV1_TILE_COLS, p.frame.tile_info.TileCols.into()),
        (vcn::AV1_TILE_ROWS, p.frame.tile_info.TileRows.into()),
        (vcn::AV1_TX_MODE, p.frame.info.TxMode as u32),
        (
            vcn::AV1_REFERENCE_MODE,
            if f.reference_select() { 2 } else { 0 },
        ),
        (
            vcn::AV1_CHROMA_FORMAT,
            (!p.color.flags.mono_chrome()).into(),
        ),
        // Each tile's bytes are given whole in `tile_info`.
        (vcn::AV1_TILE_SIZE_BYTES, 0xff),
        (
            vcn::AV1_CONTEXT_UPDATE_TILE_ID,
            p.frame.tile_info.context_update_tile_id.into(),
        ),
        (
            vcn::AV1_MAX_WIDTH,
            u32::from(p.sequence.max_frame_width_minus_1) + 1,
        ),
        (
            vcn::AV1_MAX_HEIGHT,
            u32::from(p.sequence.max_frame_height_minus_1) + 1,
        ),
        (vcn::AV1_WIDTH, p.frame_width()),
        (vcn::AV1_HEIGHT, p.extent.1),
        (vcn::AV1_SUPERRES_UPSCALED_WIDTH, p.extent.0),
        (vcn::AV1_SUPERRES_SCALE_DENOMINATOR, p.superres_denom()),
        (vcn::AV1_ORDER_HINT_BITS, p.order_hint_bits()),
        (vcn::AV1_BIT_DEPTH_LUMA_MINUS8, bit_depth),
        (vcn::AV1_BIT_DEPTH_CHROMA_MINUS8, bit_depth),
    ] {
        put(message, a, field, value);
    }
    // A matrix of 15 is the absence of one (5.9.12).
    for (field, qm) in [
        (vcn::AV1_QM_Y, q.qm_y),
        (vcn::AV1_QM_U, q.qm_u),
        (vcn::AV1_QM_V, q.qm_v),
    ] {
        put(
            message,
            a,
            field,
            if q.flags.using_qmatrix() {
                qm.into()
            } else {
                0xff
            },
        );
    }
    for (place, level) in elements(vcn::AV1_FILTER_LEVEL).zip(lf.loop_filter_level) {
        put(message, a, place, level.into());
    }
    for (place, delta) in elements(vcn::AV1_REF_DELTAS).zip(lf.loop_filter_ref_deltas) {
        put(message, a, place, delta as u32);
    }
    for (place, delta) in elements(vcn::AV1_MODE_DELTAS).zip(lf.loop_filter_mode_deltas) {
        put(message, a, place, delta as u32);
    }
    let [cols, rows] = p.tile_starts();
    for (place, start) in elements(vcn::AV1_TILE_COL_START_SB).zip(cols) {
        put(message, a, place, start);
    }
    for (place, start) in elements(vcn::AV1_TILE_ROW_START_SB).zip(rows) {
        put(message, a, place, start);
    }
    for (place, id) in elements(vcn::AV1_REF_FRAME_MAP).zip(&ids) {
        put(message, a, place, (*id).into());
    }
    for (name, (place, sign)) in elements(vcn::AV1_FRAME_REFS)
        .zip(elements(vcn::AV1_REF_FRAME_SIGN_BIAS))
        .enumerate()
    {
        put(message, a, place, p.names[name].map_or(NO_SLOT, u32::from));
        put(message, a, sign, p.sign_bias(name + 1).into());
    }

    segmentation(p, message, a);
    cdef(p.frame.cdef.filter(|_| seq.enable_cdef()), message, a);
    if let Some(g) = p.frame.film_grain.filter(|_| f.apply_grain()) {
        film_grain(p.color, g, message, a + vcn::AV1_FILM_GRAIN.0);
    }
    if let Some(r) = p.frame.restoration.filter(|_| f.UsesLr()) {
        let types = elements(vcn::AV1_FRAME_RESTORATION_TYPE).zip(r.FrameRestorationType);
        let sizes = elements(vcn::AV1_LOG2_RESTORATION_UNIT_SIZE_MINUS5).zip(r.LoopRestorationSize);
        for ((place, kind), (size_place, size)) in types.zip(sizes) {
            put(message, a, place, kind as u32);
            put(message, a, size_place, size.into());
        }
    }
    if let Some(gm) = p.frame.global_motion {
        let wm = elements(vcn::AV1_GLOBAL_MOTION).zip(gm.GmType.iter().zip(&gm.gm_params));
        for ((at, _), (&kind, params)) in wm {
            put(message, a + at, vcn::AV1_WM_WMTYPE, kind.into());
            for (place, &param) in elements(vcn::AV1_WM_WMMAT).zip(params) {
                put(message, a + at, place, param as u32);
            }
        }
    }
    let tiles = p.frame.tiles.0.iter().zip(p.frame.tiles.1);
    for ((at, _), (&offset, &size)) in elements(vcn::AV1_TILE_INFO).zip(tiles) {
        put(message, a + at, vcn::AV1_TILE_INFO_OFFSET, offset);
        put(message, a + at, vcn::AV1_TILE_INFO_SIZE, size);
    }
    package
}

fn segmentation(p: &Picture<'_>, message: &mut [u8], a: usize) {
    let q = p.frame.quantization;
    let deltas = [
        q.DeltaQYDc,
        q.DeltaQUDc,
        q.DeltaQUAc,
        q.DeltaQVDc,
        q.DeltaQVAc,
    ];
    let none = StdVideoAV1Segmentation {
        FeatureEnabled: [0; 8],
        FeatureData: [[0; 8]; 8],
    };
    let s = p
        .frame
        .segmentation
        .filter(|_| p.frame.info.flags.segmentation_enabled())
        .unwrap_or(&none);
    let mut lossless = 0;
    let mut last_active = 0;
    let mut preskip = false;
    let tables = Codec::Av1.tables_at();
    let features = elements(vcn::AV1_FEATURE_DATA).zip(elements(vcn::AV1_FEATURE_MASK));
    for (segment, ((row, _), mask)) in features.enumerate() {
        let enabled = s.FeatureEnabled[segment];
        put(message, a, mask, enabled.into());
        put(
            message,
            tables,
            (vcn::AV1_SEG_FG_SEG_FEATURE_MASK.offset + segment, 1),
            enabled.into(),
        );
        for (j, &data) in s.FeatureData[segment].iter().enumerate() {
            put(message, a + row, (4 * j, 4), i32::from(data) as u32);
            let table = (
                vcn::AV1_SEG_FG_SEG_FEATURE_DATA.offset + 2 * (8 * segment + j),
                2,
            );
            put(message, tables, table, data as u32);
            if enabled >> j & 1 != 0 {
                last_active = segment as u32;
                // SEG_LVL_REF_FRAME and after are read before `skip`.
                preskip |= j >= 5;
            }
        }
        let alt = if enabled & 1 != 0 {
            i32::from(s.FeatureData[segment][0])
        } else {
            0
        };
        let qindex = (i32::from(q.base_q_idx) + alt).clamp(0, 255);
        lossless |= u32::from(qindex == 0 && deltas.iter().all(|&d| d == 0)) << segment;
    }
    put(message, a, vcn::AV1_LAST_ACTIVE_SEGID, last_active);
    put(message, a, vcn::AV1_PRESKIP_SEGID, preskip.into());
    put(message, a, vcn::AV1_SEG_LOSSLESS_FLAG, lossless);
}

/// The block takes only the windows of the grain its noise reads
/// (7.18.3.5): luma's 64 by 64 at 9 in, each chroma's 32 by 32 at 6.
fn film_grain(
    color: &StdVideoAV1ColorConfig,
    g: &StdVideoAV1FilmGrain,
    message: &mut [u8],
    at: usize,
) {
    struct ScalingPoints<'a> {
        places: vcn::ArrayField,
        count: (usize, usize),
        values: &'a [u8],
        scaling: &'a [u8],
        n: u8,
    }
    for sp in [
        ScalingPoints {
            places: vcn::AV1_FG_SCALING_POINTS_Y,
            count: vcn::AV1_FG_NUM_Y_POINTS,
            values: &g.point_y_value[..],
            scaling: &g.point_y_scaling[..],
            n: g.num_y_points,
        },
        ScalingPoints {
            places: vcn::AV1_FG_SCALING_POINTS_CB,
            count: vcn::AV1_FG_NUM_CB_POINTS,
            values: &g.point_cb_value[..],
            scaling: &g.point_cb_scaling[..],
            n: g.num_cb_points,
        },
        ScalingPoints {
            places: vcn::AV1_FG_SCALING_POINTS_CR,
            count: vcn::AV1_FG_NUM_CR_POINTS,
            values: &g.point_cr_value[..],
            scaling: &g.point_cr_scaling[..],
            n: g.num_cr_points,
        },
    ] {
        let n = usize::from(sp.n).min(sp.values.len());
        put(message, at, sp.count, n as u32);
        let points = sp.values.iter().zip(sp.scaling).take(n);
        for (place, (&v, &s)) in elements(sp.places).zip(points) {
            put(message, at, place, u32::from(v) | u32::from(s) << 8);
        }
    }
    let less_128 = |c: i8| u32::from((c as u8).wrapping_sub(128));
    for (places, coeffs) in [
        (vcn::AV1_FG_AR_COEFFS_Y, &g.ar_coeffs_y_plus_128[..]),
        (vcn::AV1_FG_AR_COEFFS_CB, &g.ar_coeffs_cb_plus_128[..]),
        (vcn::AV1_FG_AR_COEFFS_CR, &g.ar_coeffs_cr_plus_128[..]),
    ] {
        for (place, &c) in elements(places).zip(coeffs) {
            put(message, at, place, less_128(c));
        }
    }
    let f = g.flags;
    for (field, value) in [
        (vcn::AV1_FG_APPLY_GRAIN, 1),
        (
            vcn::AV1_FG_SCALING_SHIFT,
            u32::from(g.grain_scaling_minus_8) + 8,
        ),
        (vcn::AV1_FG_AR_COEFF_LAG, g.ar_coeff_lag.min(3).into()),
        (
            vcn::AV1_FG_AR_COEFF_SHIFT,
            u32::from(g.ar_coeff_shift_minus_6) + 6,
        ),
        (vcn::AV1_FG_CB_MULT, g.cb_mult.into()),
        (vcn::AV1_FG_CB_LUMA_MULT, g.cb_luma_mult.into()),
        (vcn::AV1_FG_CB_OFFSET, g.cb_offset.into()),
        (vcn::AV1_FG_CR_MULT, g.cr_mult.into()),
        (vcn::AV1_FG_CR_LUMA_MULT, g.cr_luma_mult.into()),
        (vcn::AV1_FG_CR_OFFSET, g.cr_offset.into()),
        (vcn::AV1_FG_OVERLAP_FLAG, f.overlap_flag().into()),
        (
            vcn::AV1_FG_CLIP_TO_RESTRICTED_RANGE,
            f.clip_to_restricted_range().into(),
        ),
        (vcn::AV1_FG_BIT_DEPTH_MINUS_8, u32::from(color.BitDepth) - 8),
        (
            vcn::AV1_FG_CHROMA_SCALING_FROM_LUMA,
            f.chroma_scaling_from_luma().into(),
        ),
        (vcn::AV1_FG_GRAIN_SCALE_SHIFT, g.grain_scale_shift.into()),
        (vcn::AV1_FG_RANDOM_SEED, g.grain_seed.into()),
    ] {
        put(message, at, field, value);
    }

    let tables = grain_tables(
        &std_av1::color_config(color),
        &std_av1::film_grain_params(g),
    );
    let buf = Codec::Av1.tables_at() + vcn::AV1_SEG_FG_FG_BUF.0;
    let sample = |v: i32| u32::from(v as u16);
    struct GrainWindow {
        place: (usize, usize),
        plane: usize,
        first: usize,
        side: usize,
    }
    for win in [
        GrainWindow {
            place: vcn::AV1_FG_BUF_LUMA_GRAIN_BLOCK,
            plane: 0,
            first: 9,
            side: 64,
        },
        GrainWindow {
            place: vcn::AV1_FG_BUF_CB_GRAIN_BLOCK,
            plane: 1,
            first: 6,
            side: 32,
        },
        GrainWindow {
            place: vcn::AV1_FG_BUF_CR_GRAIN_BLOCK,
            plane: 2,
            first: 6,
            side: 32,
        },
    ] {
        let grain = &tables.grain[win.plane];
        let rows = grain[win.first..win.first + win.side].iter();
        let window = rows.flat_map(|row| &row[win.first..win.first + win.side]);
        for (n, &v) in window.enumerate() {
            put(message, buf + win.place.0, (2 * n, 2), sample(v));
        }
    }
    for (place, lut) in [
        vcn::AV1_FG_BUF_SCALING_LUT_Y,
        vcn::AV1_FG_BUF_SCALING_LUT_CB,
        vcn::AV1_FG_BUF_SCALING_LUT_CR,
    ]
    .into_iter()
    .zip(&tables.scaling)
    {
        for (n, &v) in lut.iter().enumerate() {
            put(message, buf + place.0, (2 * n, 2), sample(v));
        }
    }
}

fn cdef(c: Option<&StdVideoAV1CDEF>, message: &mut [u8], a: usize) {
    let Some(c) = c else {
        put(message, a, vcn::AV1_CDEF_DAMPING, 3);
        return;
    };
    put(
        message,
        a,
        vcn::AV1_CDEF_DAMPING,
        u32::from(c.cdef_damping_minus_3) + 3,
    );
    put(message, a, vcn::AV1_CDEF_BITS, c.cdef_bits.into());
    let strength = |pri: u8, sec: u8| u32::from(pri) << 2 | u32::from(sec & 3);
    let y = c.cdef_y_pri_strength.iter().zip(&c.cdef_y_sec_strength);
    for (place, (&pri, &sec)) in elements(vcn::AV1_CDEF_STRENGTHS).zip(y) {
        put(message, a, place, strength(pri, sec));
    }
    let uv = c.cdef_uv_pri_strength.iter().zip(&c.cdef_uv_sec_strength);
    for (place, (&pri, &sec)) in elements(vcn::AV1_CDEF_UV_STRENGTHS).zip(uv) {
        put(message, a, place, strength(pri, sec));
    }
}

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
    let one = |(offset, bytes): (usize, usize)| vcn::ArrayField {
        offset,
        bytes,
        count: 1,
    };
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

fn fill<'a>(context: &mut [u8], field: vcn::ArrayField, cdfs: impl Iterator<Item = Cdf<'a>>) {
    let vcn::ArrayField {
        offset: at,
        bytes: slot,
        count,
    } = field;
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
