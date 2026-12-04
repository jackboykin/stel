pub mod h264;
mod vcn_defs;

use vcn_defs as vcn;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub pitch: u32,
    pub rows: u32,
    pub swizzle: u32,
}

impl Layout {
    pub const fn luma_bytes(&self) -> u32 {
        self.pitch * self.rows
    }

    pub const fn bytes(&self) -> u32 {
        self.luma_bytes() + self.luma_bytes() / 2
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub handle: u32,
    pub width: u32,
    pub height: u32,
    pub slots: u32,
}

impl Session {
    pub const fn context_bytes(&self) -> u32 {
        vcn::RDECODE_SESSION_CONTEXT_SIZE + self.codec_context_bytes()
    }

    /// 192 bytes per macroblock of every slot, rows rounded to pairs
    /// (`ac_vcn_dec.c`, `calc_ctx_size_avc`).
    const fn codec_context_bytes(&self) -> u32 {
        let mbs = self.width.div_ceil(16) * self.height.div_ceil(16).next_multiple_of(2);
        self.slots * (mbs * 192).next_multiple_of(256)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Buffers {
    pub context: u64,
    pub message: u64,
    pub bitstream: u64,
    pub bitstream_bytes: u32,
    pub target: u64,
    pub setup: u64,
}

pub const MESSAGE_BYTES: usize = SCALING_AT + vcn::AVC_ITS_BYTES;

const DECODE_AT: usize = vcn::HEADER_BYTES + 2 * vcn::INDEX_BYTES;
const DYNAMIC_AT: usize = DECODE_AT + vcn::DECODE_BYTES;
const CODEC_AT: usize = DYNAMIC_AT + vcn::DYNAMIC_BYTES;
const SCALING_AT: usize = (CODEC_AT + vcn::AVC_BYTES).next_multiple_of(256);

const ENGINE_BYTES: usize = vcn::RADEON_VCN_ENGINE_INFO_SIZE as usize;
pub const PACKAGE_WORDS: usize =
    (ENGINE_BYTES + vcn::IB_PACKAGE_BYTES + vcn::DECODE_BUFFER_BYTES) / 4;

pub type Package = [u32; PACKAGE_WORDS];

pub fn create(session: &Session, at: &Buffers, message: &mut [u8]) -> Package {
    message[..vcn::HEADER_BYTES + vcn::CREATE_BYTES].fill(0);
    header(
        message,
        session,
        vcn::RDECODE_MSG_CREATE,
        vcn::HEADER_BYTES + vcn::CREATE_BYTES,
        1,
    );
    index(
        message,
        vcn::HEADER_INDEX.0,
        vcn::RDECODE_MESSAGE_CREATE,
        vcn::HEADER_BYTES,
        vcn::CREATE_BYTES,
    );
    let c = vcn::HEADER_BYTES;
    put(
        message,
        c,
        vcn::CREATE_STREAM_TYPE,
        vcn::RDECODE_CODEC_H264_PERF,
    );
    put(message, c, vcn::CREATE_WIDTH_IN_SAMPLES, session.width);
    put(message, c, vcn::CREATE_HEIGHT_IN_SAMPLES, session.height);
    package(&[(SESSION, at.context), (MESSAGE, at.message)])
}

fn decode(
    session: &Session,
    at: &Buffers,
    message: &mut [u8],
    size: (u32, u32),
    (dpb, layout): (&Layout, &Layout),
    refs: impl Iterator<Item = u64>,
    slots: u32,
) -> Package {
    message[..MESSAGE_BYTES].fill(0);
    header(
        message,
        session,
        vcn::RDECODE_MSG_DECODE,
        CODEC_AT + vcn::AVC_BYTES,
        3,
    );
    index(
        message,
        vcn::HEADER_INDEX.0,
        vcn::RDECODE_MESSAGE_DECODE,
        DECODE_AT,
        vcn::DECODE_BYTES,
    );
    index(
        message,
        vcn::HEADER_BYTES,
        vcn::RDECODE_MESSAGE_AVC,
        CODEC_AT,
        vcn::AVC_BYTES,
    );
    index(
        message,
        vcn::HEADER_BYTES + vcn::INDEX_BYTES,
        vcn::RDECODE_MESSAGE_DYNAMIC_DPB,
        DYNAMIC_AT,
        vcn::DYNAMIC_BYTES,
    );

    let buffers = [
        (SESSION, at.context),
        (MESSAGE, at.message),
        (
            CONTEXT,
            at.context + u64::from(vcn::RDECODE_SESSION_CONTEXT_SIZE),
        ),
        (SCALING, at.message + SCALING_AT as u64),
        (BITSTREAM, at.bitstream),
        (TARGET, at.target),
    ];
    let flags = buffers.iter().fold(0, |f, &((flag, ..), _)| f | flag);

    let d = DECODE_AT;
    put(
        message,
        d,
        vcn::DECODE_STREAM_TYPE,
        vcn::RDECODE_CODEC_H264_PERF,
    );
    put(
        message,
        d,
        vcn::DECODE_DECODE_FLAGS,
        vcn::RDECODE_FLAGS_USE_DYNAMIC_DPB_MASK,
    );
    put(message, d, vcn::DECODE_WIDTH_IN_SAMPLES, size.0);
    put(message, d, vcn::DECODE_HEIGHT_IN_SAMPLES, size.1);
    put(message, d, vcn::DECODE_BSD_SIZE, at.bitstream_bytes);
    put(message, d, vcn::DECODE_DT_SIZE, layout.bytes());
    put(
        message,
        d,
        vcn::DECODE_HW_CTXT_SIZE,
        session.codec_context_bytes(),
    );
    put(
        message,
        d,
        vcn::DECODE_SW_CTXT_SIZE,
        vcn::RDECODE_SESSION_CONTEXT_SIZE,
    );
    put(
        message,
        d,
        vcn::DECODE_DECODE_BUFFER_FLAGS,
        flags & !vcn::RDECODE_CMDBUF_FLAGS_SESSION_CONTEXT_BUFFER,
    );
    for (field, value) in [
        (vcn::DECODE_DB_PITCH, dpb.pitch),
        (vcn::DECODE_DB_PITCH_UV, dpb.pitch / 2),
        (vcn::DECODE_DB_ALIGNED_HEIGHT, dpb.rows),
        (vcn::DECODE_DB_SWIZZLE_MODE, dpb.swizzle),
        (
            vcn::DECODE_DB_ARRAY_MODE,
            vcn::RDECODE_ARRAY_MODE_ADDRLIB_SEL_GFX11,
        ),
        (vcn::DECODE_DT_PITCH, layout.pitch),
        (vcn::DECODE_DT_UV_PITCH, layout.pitch / 2),
        (vcn::DECODE_DT_SWIZZLE_MODE, layout.swizzle),
        (
            vcn::DECODE_DT_ARRAY_MODE,
            vcn::RDECODE_ARRAY_MODE_ADDRLIB_SEL_GFX11,
        ),
        (vcn::DECODE_DT_LUMA_TOP_OFFSET, 0),
        (vcn::DECODE_DT_CHROMA_TOP_OFFSET, layout.luma_bytes()),
        (vcn::DECODE_MIF_WRC_EN, 1),
    ] {
        put(message, d, field, value);
    }

    let p = DYNAMIC_AT;
    for (field, value) in [
        (vcn::DYNAMIC_DPB_LUMA_PITCH, dpb.pitch),
        (vcn::DYNAMIC_DPB_LUMA_ALIGNED_HEIGHT, dpb.rows),
        (vcn::DYNAMIC_DPB_LUMA_ALIGNED_SIZE, dpb.luma_bytes()),
        (vcn::DYNAMIC_DPB_CHROMA_PITCH, dpb.pitch / 2),
        (vcn::DYNAMIC_DPB_CHROMA_ALIGNED_HEIGHT, dpb.rows / 2),
        (vcn::DYNAMIC_DPB_CHROMA_ALIGNED_SIZE, dpb.luma_bytes() / 2),
        (vcn::DYNAMIC_DPB_ARRAY_SIZE, slots),
    ] {
        put(message, p, field, value);
    }
    put_va(
        message,
        p,
        vcn::DYNAMIC_DPB_CURR_HI,
        vcn::DYNAMIC_DPB_CURR_LO,
        at.setup,
    );
    for (n, va) in refs.enumerate() {
        put(
            message,
            p + n * 4,
            vcn::DYNAMIC_DPB_ADDR_HI,
            (va >> 32) as u32,
        );
        put(message, p + n * 4, vcn::DYNAMIC_DPB_ADDR_LO, va as u32);
    }
    package(&buffers)
}

fn header(message: &mut [u8], session: &Session, kind: u32, total: usize, parts: u32) {
    put(
        message,
        0,
        vcn::HEADER_HEADER_SIZE,
        vcn::HEADER_BYTES as u32,
    );
    put(message, 0, vcn::HEADER_TOTAL_SIZE, total as u32);
    put(message, 0, vcn::HEADER_NUM_BUFFERS, parts);
    put(message, 0, vcn::HEADER_MSG_TYPE, kind);
    put(message, 0, vcn::HEADER_STREAM_HANDLE, session.handle);
}

fn index(message: &mut [u8], at: usize, id: u32, offset: usize, bytes: usize) {
    put(message, at, vcn::INDEX_MESSAGE_ID, id);
    put(message, at, vcn::INDEX_OFFSET, offset as u32);
    put(message, at, vcn::INDEX_SIZE, bytes as u32);
}

type Place = (u32, (usize, usize), (usize, usize));

const SESSION: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_SESSION_CONTEXT_BUFFER,
    vcn::DECODE_BUFFER_SESSION_CONTEX_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_SESSION_CONTEX_BUFFER_ADDRESS_LO,
);
const MESSAGE: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_MSG_BUFFER,
    vcn::DECODE_BUFFER_MSG_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_MSG_BUFFER_ADDRESS_LO,
);
const CONTEXT: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_CONTEXT_BUFFER,
    vcn::DECODE_BUFFER_CONTEXT_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_CONTEXT_BUFFER_ADDRESS_LO,
);
const SCALING: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_IT_SCALING_BUFFER,
    vcn::DECODE_BUFFER_IT_SCLR_TABLE_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_IT_SCLR_TABLE_BUFFER_ADDRESS_LO,
);
const BITSTREAM: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_BITSTREAM_BUFFER,
    vcn::DECODE_BUFFER_BITSTREAM_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_BITSTREAM_BUFFER_ADDRESS_LO,
);
const TARGET: Place = (
    vcn::RDECODE_CMDBUF_FLAGS_DECODING_TARGET_BUFFER,
    vcn::DECODE_BUFFER_TARGET_BUFFER_ADDRESS_HI,
    vcn::DECODE_BUFFER_TARGET_BUFFER_ADDRESS_LO,
);

/// Framed by the engine header and tail `ac_vcn.c` writes
/// (`ac_vcn_sq_header`, `ac_vcn_sq_tail`).
fn package(buffers: &[(Place, u64)]) -> Package {
    let mut b = [0u8; PACKAGE_WORDS * 4];
    for (n, word) in [
        vcn::RADEON_VCN_ENGINE_INFO_SIZE,
        vcn::RADEON_VCN_ENGINE_INFO,
        vcn::RADEON_VCN_ENGINE_TYPE_DECODE,
        (PACKAGE_WORDS * 4) as u32,
    ]
    .into_iter()
    .enumerate()
    {
        b[n * 4..][..4].copy_from_slice(&word.to_le_bytes());
    }
    put(
        &mut b,
        ENGINE_BYTES,
        vcn::IB_PACKAGE_PACKAGE_SIZE,
        (vcn::IB_PACKAGE_BYTES + vcn::DECODE_BUFFER_BYTES) as u32,
    );
    put(
        &mut b,
        ENGINE_BYTES,
        vcn::IB_PACKAGE_PACKAGE_TYPE,
        vcn::RDECODE_IB_PARAM_DECODE_BUFFER,
    );
    let at = ENGINE_BYTES + vcn::IB_PACKAGE_BYTES;
    let mut valid = 0;
    for &((flag, hi, lo), va) in buffers {
        put_va(&mut b, at, hi, lo, va);
        valid |= flag;
    }
    put(&mut b, at, vcn::DECODE_BUFFER_VALID_BUF_FLAG, valid);
    core::array::from_fn(|n| {
        u32::from_le_bytes([b[4 * n], b[4 * n + 1], b[4 * n + 2], b[4 * n + 3]])
    })
}

fn put(m: &mut [u8], at: usize, (offset, bytes): (usize, usize), value: u32) {
    m[at + offset..][..bytes].copy_from_slice(&value.to_le_bytes()[..bytes]);
}

fn put_va(m: &mut [u8], at: usize, hi: (usize, usize), lo: (usize, usize), va: u64) {
    put(m, at, hi, (va >> 32) as u32);
    put(m, at, lo, va as u32);
}
