use super::messages_defs as vcn;

pub const ENGINE_BYTES: usize = vcn::RADEON_VCN_ENGINE_INFO_SIZE as usize;
pub const BODY_AT: usize = ENGINE_BYTES + vcn::IB_PACKAGE_BYTES;

pub fn framed<const N: usize>(engine: u32, kind: u32) -> [u32; N] {
    let mut w = [0; N];
    let header = [
        vcn::RADEON_VCN_ENGINE_INFO_SIZE,
        vcn::RADEON_VCN_ENGINE_INFO,
        engine,
        (N * 4) as u32,
    ];
    w[..header.len()].copy_from_slice(&header);
    let package = (N * 4 - ENGINE_BYTES) as u32;
    set(&mut w, ENGINE_BYTES, vcn::IB_PACKAGE_PACKAGE_SIZE, package);
    set(&mut w, ENGINE_BYTES, vcn::IB_PACKAGE_PACKAGE_TYPE, kind);
    w
}

pub fn set(words: &mut [u32], at: usize, (offset, bytes): (usize, usize), value: u32) {
    debug_assert!((at + offset).is_multiple_of(4) && bytes == 4);
    words[(at + offset) / 4] = value;
}

pub const WRITE_MEMORY_WORDS: usize = (BODY_AT + vcn::WRITE_MEMORY_BYTES) / 4;

pub fn write_memory(va: u64, value: u32) -> [u32; WRITE_MEMORY_WORDS] {
    let mut w = framed(
        vcn::RADEON_VCN_ENGINE_TYPE_COMMON,
        vcn::RADEON_VCN_IB_COMMON_OP_WRITEMEMORY,
    );
    set(
        &mut w,
        BODY_AT,
        vcn::WRITE_MEMORY_DEST_ADDR_HI,
        (va >> 32) as u32,
    );
    set(&mut w, BODY_AT, vcn::WRITE_MEMORY_DEST_ADDR_LO, va as u32);
    set(&mut w, BODY_AT, vcn::WRITE_MEMORY_DATA, value);
    w
}
