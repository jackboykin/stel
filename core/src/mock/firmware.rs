use std::vec;
use std::vec::Vec;

use super::super::fw_defs::{
    DMUB_FW_META_FW_REGION_SIZE, DMUB_FW_META_FW_VERSION, DMUB_FW_META_MAGIC,
    DMUB_FW_META_MAGIC_VALUE, DMUB_FW_META_SHARED_STATE_SIZE, DMUB_FW_META_SIZE,
    DMUB_FW_META_TRACE_BUFFER_SIZE, PSP_FOOTER_BYTES_256, PSP_FW_TYPE_PSP_DBG_DRV,
    PSP_FW_TYPE_PSP_INTF_DRV, PSP_FW_TYPE_PSP_IPKEYMGR_DRV, PSP_FW_TYPE_PSP_KDB,
    PSP_FW_TYPE_PSP_RAS_DRV, PSP_FW_TYPE_PSP_RL, PSP_FW_TYPE_PSP_SOC_DRV, PSP_FW_TYPE_PSP_SOS,
    PSP_FW_TYPE_PSP_SPL, PSP_FW_TYPE_PSP_SYS_DRV, PSP_FW_TYPE_PSP_TOC, PSP_HEADER_BYTES_256,
};
use super::micro::MICRO_VERSION;

fn write_common_hdr(
    buf: &mut [u8],
    hdr_sz: u32,
    maj: u16,
    min: u16,
    ucode_ver: u32,
    off: u32,
    sz: u32,
) {
    let total = buf.len() as u32;
    buf[0..4].copy_from_slice(&total.to_le_bytes());
    buf[4..8].copy_from_slice(&hdr_sz.to_le_bytes());
    buf[8..10].copy_from_slice(&maj.to_le_bytes());
    buf[10..12].copy_from_slice(&min.to_le_bytes());
    buf[16..20].copy_from_slice(&ucode_ver.to_le_bytes());
    buf[20..24].copy_from_slice(&sz.to_le_bytes());
    buf[24..28].copy_from_slice(&off.to_le_bytes());
}

pub(super) fn psp_package() -> Vec<u8> {
    const TYPES: [u32; 11] = [
        PSP_FW_TYPE_PSP_KDB,
        PSP_FW_TYPE_PSP_SPL,
        PSP_FW_TYPE_PSP_SYS_DRV,
        PSP_FW_TYPE_PSP_SOC_DRV,
        PSP_FW_TYPE_PSP_INTF_DRV,
        PSP_FW_TYPE_PSP_DBG_DRV,
        PSP_FW_TYPE_PSP_RAS_DRV,
        PSP_FW_TYPE_PSP_IPKEYMGR_DRV,
        PSP_FW_TYPE_PSP_SOS,
        PSP_FW_TYPE_PSP_TOC,
        PSP_FW_TYPE_PSP_RL,
    ];
    // Matches real psp_14_0_3_sos.bin: ucode_array_offset_bytes = 256, each entry's
    // `offset_bytes` is relative to 256, and `$PS1` sits at `256 + offset_bytes + 16`.
    let base = 256usize;
    let entry_sz = 256usize;
    let mut buf = vec![0u8; base + TYPES.len() * entry_sz];
    write_common_hdr(
        &mut buf,
        256,
        2,
        1,
        0x003a_1214,
        base as u32,
        (TYPES.len() * entry_sz) as u32,
    );
    buf[32..36].copy_from_slice(&(TYPES.len() as u32).to_le_bytes());
    for (i, &ty) in TYPES.iter().enumerate() {
        let rel_off = (i * entry_sz) as u32;
        let rec = 40 + i * 16;
        buf[rec..rec + 4].copy_from_slice(&ty.to_le_bytes());
        buf[rec + 4..rec + 8].copy_from_slice(&0x003a_1214u32.to_le_bytes());
        buf[rec + 8..rec + 12].copy_from_slice(&rel_off.to_le_bytes());
        buf[rec + 12..rec + 16].copy_from_slice(&(entry_sz as u32).to_le_bytes());
        let abs = base + rel_off as usize;
        buf[abs + 16..abs + 20].copy_from_slice(b"$PS1");
    }
    buf
}

pub(super) fn smc() -> Vec<u8> {
    let mut buf = vec![0xab; 512];
    write_common_hdr(&mut buf, 256, 2, 0, 0x0068_0e00, 256, 256);
    buf
}

pub(super) const VCN_BYTES: u32 = 256;
pub(super) const VCN_BYTE: u8 = 0x77;

pub(super) fn vcn() -> Vec<u8> {
    let mut buf = vec![VCN_BYTE; 256 + VCN_BYTES as usize];
    write_common_hdr(&mut buf, 256, 1, 0, 1, 256, VCN_BYTES);
    buf
}

pub(super) const MICRO_CODE_AT: usize = 256;
pub(super) const MICRO_STATE_BYTES: u32 = 0x1a240;
pub(super) const MICRO_TRACE_BYTES: u32 = 0x10010;
pub(super) const MICRO_SHARED_BYTES: u32 = 1280;

pub(super) fn micro() -> Vec<u8> {
    let code = PSP_HEADER_BYTES_256 + 512 + DMUB_FW_META_SIZE + 4 + PSP_FOOTER_BYTES_256;
    let mut buf = vec![0x99; MICRO_CODE_AT + code];
    write_common_hdr(
        &mut buf,
        40,
        1,
        0,
        MICRO_VERSION,
        MICRO_CODE_AT as u32,
        code as u32,
    );
    buf[32..36].copy_from_slice(&(code as u32).to_le_bytes());
    buf[36..40].copy_from_slice(&0u32.to_le_bytes());
    let says = buf.len() - PSP_FOOTER_BYTES_256 - 4 - DMUB_FW_META_SIZE;
    for (at, word) in [
        (DMUB_FW_META_MAGIC_VALUE, DMUB_FW_META_MAGIC),
        (DMUB_FW_META_FW_REGION_SIZE, MICRO_STATE_BYTES),
        (DMUB_FW_META_TRACE_BUFFER_SIZE, MICRO_TRACE_BYTES),
        (DMUB_FW_META_FW_VERSION, MICRO_VERSION),
        (DMUB_FW_META_SHARED_STATE_SIZE, MICRO_SHARED_BYTES),
    ] {
        buf[says + at..says + at + 4].copy_from_slice(&word.to_le_bytes());
    }
    buf
}

pub(super) fn sdma_v3() -> Vec<u8> {
    let mut buf = vec![0xcd; 512];
    write_common_hdr(&mut buf, 256, 3, 0, 1, 256, 256);
    buf[36..40].copy_from_slice(&256u32.to_le_bytes());
    buf[40..44].copy_from_slice(&256u32.to_le_bytes());
    buf
}

pub(super) fn imu() -> Vec<u8> {
    let mut buf = vec![0x33; 512];
    write_common_hdr(&mut buf, 256, 1, 0, 1, 256, 256);
    buf[32..36].copy_from_slice(&128u32.to_le_bytes());
    buf[40..44].copy_from_slice(&128u32.to_le_bytes());
    buf
}

pub(super) fn rlc() -> Vec<u8> {
    let mut buf = vec![0x44; 1024];
    write_common_hdr(&mut buf, 256, 2, 2, 1, 256, 128);
    struct RlcSection {
        sz_off: usize,
        off_off: usize,
        data_off: u32,
    }
    for s in [
        RlcSection {
            sz_off: 132,
            off_off: 136,
            data_off: 384,
        },
        RlcSection {
            sz_off: 148,
            off_off: 152,
            data_off: 512,
        },
        RlcSection {
            sz_off: 156,
            off_off: 160,
            data_off: 640,
        },
        RlcSection {
            sz_off: 164,
            off_off: 168,
            data_off: 768,
        },
    ] {
        buf[s.sz_off..s.sz_off + 4].copy_from_slice(&128u32.to_le_bytes());
        buf[s.off_off..s.off_off + 4].copy_from_slice(&s.data_off.to_le_bytes());
    }
    buf
}

pub(super) fn rs64(ucode_ver: u32, start_addr: u64) -> Vec<u8> {
    let mut buf = vec![0x55; 768];
    write_common_hdr(&mut buf, 256, 2, 0, ucode_ver, 256, 512);
    buf[36..40].copy_from_slice(&256u32.to_le_bytes());
    buf[40..44].copy_from_slice(&256u32.to_le_bytes());
    buf[44..48].copy_from_slice(&256u32.to_le_bytes());
    buf[48..52].copy_from_slice(&512u32.to_le_bytes());
    buf[52..56].copy_from_slice(&(start_addr as u32).to_le_bytes());
    buf[56..60].copy_from_slice(&((start_addr >> 32) as u32).to_le_bytes());
    buf
}

pub(super) fn uni_mes(fw_ver: u32) -> Vec<u8> {
    let mut buf = vec![0x66; 768];
    write_common_hdr(&mut buf, 256, 1, 0, 0, 256, 512);
    buf[32..36].copy_from_slice(&0u32.to_le_bytes());
    buf[36..40].copy_from_slice(&256u32.to_le_bytes());
    buf[40..44].copy_from_slice(&256u32.to_le_bytes());
    buf[48..52].copy_from_slice(&256u32.to_le_bytes());
    buf[52..56].copy_from_slice(&512u32.to_le_bytes());
    buf[56..60].copy_from_slice(&0x0000_4000u32.to_le_bytes());
    buf[64..68].copy_from_slice(&0x0000_8000u32.to_le_bytes());
    buf[256 + 96..256 + 100].copy_from_slice(&fw_ver.to_le_bytes());
    buf
}
