pub mod av1;
pub mod h264;

use stel_core::vcn::messages::{BODY_AT, framed, set};
use stel_core::vcn::messages_defs as vcn;

/// The block reads a reference right only in a 2d swizzle, and finds its
/// chroma [`Layout::chroma_after`] bytes past the luma address it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub luma: Plane,
    pub chroma: Plane,
    pub swizzle: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plane {
    pub offset: u32,
    pub pitch: u32,
    pub rows: u32,
}

impl Plane {
    pub const fn bytes(&self) -> u32 {
        self.pitch * self.rows
    }

    const fn end(&self) -> u32 {
        self.offset + self.bytes()
    }
}

impl Layout {
    pub const fn bytes(&self) -> u32 {
        let (luma, chroma) = (self.luma.end(), self.chroma.end());
        if luma > chroma { luma } else { chroma }
    }

    pub const fn chroma_after(&self) -> u32 {
        self.chroma.offset - self.luma.offset
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    Av1,
}

impl Codec {
    pub const fn slots(self) -> u32 {
        match self {
            Codec::H264 => h264::SLOTS,
            Codec::Av1 => av1::SLOTS,
        }
    }

    /// The end of the indices the block can name a slot by: h.264 names
    /// any its field holds, av1 only those it keeps.
    pub const fn slot_end(self) -> u8 {
        match self {
            Codec::H264 => h264::SLOT_END,
            Codec::Av1 => av1::SLOTS as u8,
        }
    }

    const fn stream(self) -> u32 {
        match self {
            Codec::H264 => vcn::RDECODE_CODEC_H264_PERF,
            Codec::Av1 => vcn::RDECODE_CODEC_AV1,
        }
    }

    const fn message(self) -> (u32, usize) {
        match self {
            Codec::H264 => (vcn::RDECODE_MESSAGE_AVC, vcn::AVC_BYTES),
            Codec::Av1 => (vcn::RDECODE_MESSAGE_AV1, vcn::AV1_BYTES),
        }
    }

    const fn tables(self) -> (Place, usize) {
        match self {
            Codec::H264 => (SCALING, vcn::AVC_ITS_BYTES),
            Codec::Av1 => (PROB_TBL, vcn::AV1_SEG_FG_BYTES),
        }
    }

    pub const fn tables_at(self) -> usize {
        (CODEC_AT + self.message().1).next_multiple_of(MESSAGE_ALIGN as usize)
    }

    const fn message_bytes(self) -> usize {
        self.tables_at() + self.tables().1
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Session {
    pub handle: u32,
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    /// How many pictures the firmware keeps what it needs of.
    pub contexts: u32,
}

impl Session {
    pub const fn context_bytes(&self) -> u32 {
        CODEC_CONTEXT_AT + self.codec_context_bytes()
    }

    pub fn codec_context(&self) -> Vec<u8> {
        match self.codec {
            Codec::H264 => Vec::new(),
            Codec::Av1 => av1::default_contexts(),
        }
    }

    /// For h.264, 192 bytes per macroblock of every context, rows rounded
    /// to pairs (`ac_vcn_dec.c`, `calc_ctx_size_avc`); av1's is one size,
    /// whatever the session.
    const fn codec_context_bytes(&self) -> u32 {
        match self.codec {
            Codec::H264 => {
                let mbs = self.width.div_ceil(16) * self.height.div_ceil(16).next_multiple_of(2);
                self.contexts * (mbs * 192).next_multiple_of(256)
            }
            Codec::Av1 => vcn::AV1_CONTEXT_BYTES as u32,
        }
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

const fn pairs(chroma: &Plane) -> u32 {
    chroma.pitch / 2
}

pub const MESSAGE_BYTES: usize = {
    let (h264, av1) = (Codec::H264.message_bytes(), Codec::Av1.message_bytes());
    if h264 > av1 { h264 } else { av1 }
};
pub const CODEC_CONTEXT_AT: u32 = vcn::RDECODE_SESSION_CONTEXT_SIZE;
pub const CREATE_MESSAGE_BYTES: usize = vcn::HEADER_BYTES + vcn::CREATE_BYTES;
pub const MESSAGE_ALIGN: u64 = 256;
/// What a picture's slices start at a multiple of in their buffer, and what
/// their length is a multiple of.
pub const BITSTREAM_ALIGN: u64 = 256;
pub const BITSTREAM_BYTES_ALIGN: u64 = 128;

const DECODE_AT: usize = vcn::HEADER_BYTES + 2 * vcn::INDEX_BYTES;
const DYNAMIC_AT: usize = DECODE_AT + vcn::DECODE_BYTES;
const CODEC_AT: usize = DYNAMIC_AT + vcn::DYNAMIC_BYTES;

pub const PACKAGE_WORDS: usize = (BODY_AT + vcn::DECODE_BUFFER_BYTES) / 4;

pub type Package = [u32; PACKAGE_WORDS];

/// `at` is where the block will find `message`.
pub fn create(session: &Session, context: u64, at: u64, message: &mut [u8]) -> Package {
    message[..CREATE_MESSAGE_BYTES].fill(0);
    header(
        message,
        session,
        vcn::RDECODE_MSG_CREATE,
        CREATE_MESSAGE_BYTES,
        1,
    );
    index(
        message,
        vcn::HEADER_INDEX.offset,
        vcn::RDECODE_MESSAGE_CREATE,
        vcn::HEADER_BYTES,
        vcn::CREATE_BYTES,
    );
    let c = vcn::HEADER_BYTES;
    put(message, c, vcn::CREATE_STREAM_TYPE, session.codec.stream());
    put(message, c, vcn::CREATE_WIDTH_IN_SAMPLES, session.width);
    put(message, c, vcn::CREATE_HEIGHT_IN_SAMPLES, session.height);
    package(&[(SESSION, context), (MESSAGE, at)])
}

fn decode(
    session: &Session,
    at: &Buffers,
    message: &mut [u8],
    size: (u32, u32),
    (dpb, layout): (&Layout, &Layout),
    refs: impl Iterator<Item = u64>,
    dpb_size: u32,
) -> Package {
    let codec = session.codec;
    let (id, bytes) = codec.message();
    message[..MESSAGE_BYTES].fill(0);
    header(
        message,
        session,
        vcn::RDECODE_MSG_DECODE,
        CODEC_AT + bytes,
        3,
    );
    index(
        message,
        vcn::HEADER_INDEX.offset,
        vcn::RDECODE_MESSAGE_DECODE,
        DECODE_AT,
        vcn::DECODE_BYTES,
    );
    index(message, vcn::HEADER_BYTES, id, CODEC_AT, bytes);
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
        (CONTEXT, at.context + u64::from(CODEC_CONTEXT_AT)),
        (codec.tables().0, at.message + codec.tables_at() as u64),
        (BITSTREAM, at.bitstream),
        (TARGET, at.target),
    ];
    let flags = buffers.iter().fold(0, |f, &(place, _)| f | place.flag);

    let d = DECODE_AT;
    put(message, d, vcn::DECODE_STREAM_TYPE, codec.stream());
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
        (vcn::DECODE_DB_PITCH, dpb.luma.pitch),
        (vcn::DECODE_DB_PITCH_UV, pairs(&dpb.chroma)),
        (vcn::DECODE_DB_ALIGNED_HEIGHT, dpb.luma.rows),
        (vcn::DECODE_DB_SWIZZLE_MODE, dpb.swizzle),
        (
            vcn::DECODE_DB_ARRAY_MODE,
            vcn::RDECODE_ARRAY_MODE_ADDRLIB_SEL_GFX11,
        ),
        (vcn::DECODE_DT_PITCH, layout.luma.pitch),
        (vcn::DECODE_DT_UV_PITCH, pairs(&layout.chroma)),
        (vcn::DECODE_DT_SWIZZLE_MODE, layout.swizzle),
        (
            vcn::DECODE_DT_ARRAY_MODE,
            vcn::RDECODE_ARRAY_MODE_ADDRLIB_SEL_GFX11,
        ),
        (vcn::DECODE_DT_LUMA_TOP_OFFSET, layout.luma.offset),
        (vcn::DECODE_DT_CHROMA_TOP_OFFSET, layout.chroma.offset),
        (vcn::DECODE_MIF_WRC_EN, 1),
    ] {
        put(message, d, field, value);
    }

    let p = DYNAMIC_AT;
    for (field, value) in [
        (vcn::DYNAMIC_DPB_LUMA_PITCH, dpb.luma.pitch),
        (vcn::DYNAMIC_DPB_LUMA_ALIGNED_HEIGHT, dpb.luma.rows),
        (vcn::DYNAMIC_DPB_LUMA_ALIGNED_SIZE, dpb.chroma_after()),
        (vcn::DYNAMIC_DPB_CHROMA_PITCH, pairs(&dpb.chroma)),
        (vcn::DYNAMIC_DPB_CHROMA_ALIGNED_HEIGHT, dpb.chroma.rows),
        (vcn::DYNAMIC_DPB_CHROMA_ALIGNED_SIZE, dpb.chroma.bytes()),
        (vcn::DYNAMIC_DPB_ARRAY_SIZE, dpb_size),
    ] {
        put(message, p, field, value);
    }
    let luma = |va: u64| va + u64::from(dpb.luma.offset);
    put_va(
        message,
        p,
        vcn::DYNAMIC_DPB_CURR_HI,
        vcn::DYNAMIC_DPB_CURR_LO,
        luma(at.setup),
    );
    let places = elements(vcn::DYNAMIC_DPB_ADDR_HI).zip(elements(vcn::DYNAMIC_DPB_ADDR_LO));
    for ((hi, lo), va) in places.zip(refs.map(luma)) {
        put_va(message, p, hi, lo, va);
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

#[derive(Clone, Copy)]
struct Place {
    flag: u32,
    hi: (usize, usize),
    lo: (usize, usize),
}

const SESSION: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_SESSION_CONTEXT_BUFFER,
    hi: vcn::DECODE_BUFFER_SESSION_CONTEX_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_SESSION_CONTEX_BUFFER_ADDRESS_LO,
};
const MESSAGE: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_MSG_BUFFER,
    hi: vcn::DECODE_BUFFER_MSG_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_MSG_BUFFER_ADDRESS_LO,
};
const CONTEXT: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_CONTEXT_BUFFER,
    hi: vcn::DECODE_BUFFER_CONTEXT_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_CONTEXT_BUFFER_ADDRESS_LO,
};
const SCALING: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_IT_SCALING_BUFFER,
    hi: vcn::DECODE_BUFFER_IT_SCLR_TABLE_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_IT_SCLR_TABLE_BUFFER_ADDRESS_LO,
};
const BITSTREAM: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_BITSTREAM_BUFFER,
    hi: vcn::DECODE_BUFFER_BITSTREAM_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_BITSTREAM_BUFFER_ADDRESS_LO,
};
const PROB_TBL: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_PROB_TBL_BUFFER,
    hi: vcn::DECODE_BUFFER_PROB_TBL_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_PROB_TBL_BUFFER_ADDRESS_LO,
};
const TARGET: Place = Place {
    flag: vcn::RDECODE_CMDBUF_FLAGS_DECODING_TARGET_BUFFER,
    hi: vcn::DECODE_BUFFER_TARGET_BUFFER_ADDRESS_HI,
    lo: vcn::DECODE_BUFFER_TARGET_BUFFER_ADDRESS_LO,
};

fn package(buffers: &[(Place, u64)]) -> Package {
    let mut w = framed(
        vcn::RADEON_VCN_ENGINE_TYPE_DECODE,
        vcn::RDECODE_IB_PARAM_DECODE_BUFFER,
    );
    let mut valid = 0;
    for &(place, va) in buffers {
        set(&mut w, BODY_AT, place.hi, (va >> 32) as u32);
        set(&mut w, BODY_AT, place.lo, va as u32);
        valid |= place.flag;
    }
    set(&mut w, BODY_AT, vcn::DECODE_BUFFER_VALID_BUF_FLAG, valid);
    w
}

/// The place of each element of an array, which the block has no more of.
fn elements(field: vcn::ArrayField) -> impl Iterator<Item = (usize, usize)> {
    (0..field.count).map(move |n| (field.offset + n * field.bytes, field.bytes))
}

fn put(m: &mut [u8], at: usize, (offset, bytes): (usize, usize), value: u32) {
    m[at + offset..][..bytes].copy_from_slice(&value.to_le_bytes()[..bytes]);
}

fn put_va(m: &mut [u8], at: usize, hi: (usize, usize), lo: (usize, usize), va: u64) {
    put(m, at, hi, (va >> 32) as u32);
    put(m, at, lo, va as u32);
}
