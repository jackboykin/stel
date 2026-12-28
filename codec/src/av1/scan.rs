use super::tables_defs;
use super::tile::{H_ADST, H_DCT, H_FLIPADST, V_ADST, V_DCT, V_FLIPADST};

static DEFAULT: [&[u16]; 19] = [
    &default_scan::<16>(4),
    &default_scan::<64>(8),
    &default_scan::<256>(16),
    &DEFAULT_32X32,
    &DEFAULT_32X32,
    &default_scan::<32>(4),
    &default_scan::<32>(8),
    &default_scan::<128>(8),
    &default_scan::<128>(16),
    &DEFAULT_16X32,
    &DEFAULT_32X16,
    &DEFAULT_32X32,
    &DEFAULT_32X32,
    &default_scan::<64>(4),
    &default_scan::<64>(16),
    &default_scan::<256>(8),
    &default_scan::<256>(32),
    &DEFAULT_16X32,
    &DEFAULT_32X16,
];
static DEFAULT_32X32: [u16; 1024] = default_scan(32);
static DEFAULT_16X32: [u16; 512] = default_scan(16);
static DEFAULT_32X16: [u16; 512] = default_scan(32);

static MCOL: [[&[u16]; 3]; 3] = [
    [&mcol::<16>(4), &mcol::<32>(4), &mcol::<64>(4)],
    [&mcol::<32>(8), &mcol::<64>(8), &mcol::<128>(8)],
    [&mcol::<64>(16), &mcol::<128>(16), &mcol::<256>(16)],
];
static MROW: [u16; 256] = mcol(256);

const fn default_scan<const N: usize>(w: usize) -> [u16; N] {
    let h = N / w;
    let mut scan = [0; N];
    let (mut at, mut diagonal) = (0, 0);
    while at < N {
        let down = w < h || w == h && diagonal % 2 == 1;
        let mut step = 0;
        while step <= diagonal {
            let y = if down { step } else { diagonal - step };
            let x = diagonal - y;
            if x < w && y < h {
                scan[at] = (y * w + x) as u16;
                at += 1;
            }
            step += 1;
        }
        diagonal += 1;
    }
    scan
}

const fn mcol<const N: usize>(w: usize) -> [u16; N] {
    let h = N / w;
    let mut scan = [0; N];
    let mut at = 0;
    while at < N {
        scan[at] = (at % h * w + at / h) as u16;
        at += 1;
    }
    scan
}

pub(super) fn get_scan(tx_sz: usize, plane_tx_type: u8) -> &'static [u16] {
    let (w, h) = (
        tables_defs::TX_WIDTH_LOG2[tx_sz],
        tables_defs::TX_HEIGHT_LOG2[tx_sz],
    );
    match plane_tx_type {
        V_DCT | V_ADST | V_FLIPADST => &MROW[..1 << (w + h)],
        H_DCT | H_ADST | H_FLIPADST => MCOL[w - 2][h - 2],
        _ => DEFAULT[tx_sz],
    }
}
