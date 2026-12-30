//! Vertex attributes wherever they may lie: Vulkan has an attribute's address
//! be a multiple of its component's size, not of the whole attribute's.

use stel_vk_defs::{
    ComponentName, FORMATS, FormatDesc, NumericFormat, VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT,
    VK_FORMAT_R32_UINT, VkVertexInputAttributeDescription,
};

use crate::seed::{self, Seed};
use crate::vk::{Command, Draw, Gpu, Inputs};
use crate::{Listed, Verdict};

/// `shaders/fetch.vert`, by `glslangValidator -V --target-env vulkan1.0 -g0`
/// with `-DT=vec4 -DBITS=floatBitsToUint`, or an ivec4 or uvec4 by `uvec4`.
const FLOAT: &[u8] = include_bytes!("../shaders/fetch_float.spv");
const INT: &[u8] = include_bytes!("../shaders/fetch_int.spv");
const UINT: &[u8] = include_bytes!("../shaders/fetch_uint.spv");

const VERTICES: usize = 5;
/// How far each case also moves the binding.
const SHIFTS: usize = 8;

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    let mut l = Listed::default();
    if !crate::draws() {
        l.unoffered("draws, as --draws is not given".into());
        return l;
    }
    if !gpu.captures() {
        l.unoffered("transform feedback".into());
        return l;
    }
    for f in FORMATS {
        let Some(each) = component(f) else { continue };
        if gpu.buffer_features(f.format) & VK_FORMAT_FEATURE_VERTEX_BUFFER_BIT == 0 {
            l.unoffered(format!("{} attributes", f.name));
            continue;
        }
        let whole = usize::from(f.block_size);
        for offset in (0..whole.min(8)).step_by(each) {
            for stride in (whole..).step_by(each).take(4) {
                l.case(format!("{}.{offset}.{stride}", f.name), move |gpu| {
                    case(gpu, f, each, offset, stride)
                });
            }
        }
    }
    l
}

fn component(f: &FormatDesc) -> Option<usize> {
    let bits = f.components.first()?.bits?;
    let alike = f.components.iter().all(|c| c.bits == Some(bits));
    let plain = f.packed.is_none() && f.compressed.is_none() && f.chroma.is_none();
    let coloured = !matches!(f.components[0].name, ComponentName::D | ComponentName::S);
    let shown = f.components[0].numeric_format != NumericFormat::Srgb;
    (alike && plain && coloured && shown && matches!(bits, 8 | 16 | 32))
        .then_some(usize::from(bits / 8))
}

fn case(
    gpu: &mut Gpu,
    f: &'static FormatDesc,
    each: usize,
    offset: usize,
    stride: usize,
) -> Result<Verdict, String> {
    let mut s = Seed::new(seed::hash(&format!("{}{offset}/{stride}", f.name)));
    let data = s.bytes(SHIFTS + offset + stride * VERTICES + usize::from(f.block_size));
    let beside: Vec<u32> = (0..VERTICES).map(|_| s.word()).collect();
    let beside_bytes: Vec<u8> = beside.iter().flat_map(|w| w.to_le_bytes()).collect();
    let vertices = [gpu.vertices(&data)?, gpu.vertices(&beside_bytes)?];
    let shifts: Vec<usize> = (0..SHIFTS).step_by(each).collect();
    let captured = gpu.captured(shifts.len() * VERTICES * 32)?;
    let attribute = |location, format, offset| VkVertexInputAttributeDescription {
        location,
        binding: location,
        format,
        offset,
    };
    let inputs = Inputs {
        strides: &[stride as u32, 4],
        attributes: &[
            attribute(0, f.format, offset as u32),
            attribute(1, VK_FORMAT_R32_UINT, 0),
        ],
    };
    let number = f.components[0].numeric_format;
    let spv = match number {
        NumericFormat::Uint => UINT,
        NumericFormat::Sint => INT,
        _ => FLOAT,
    };
    let fetcher = gpu.fetcher(&words(spv), &inputs)?;
    let draws: Vec<Command> = (0..)
        .zip(&shifts)
        .map(|(n, &shift)| {
            Command::Draw(Draw {
                fetcher,
                bound: vec![(vertices[0], shift as u64), (vertices[1], 0)],
                captured: (captured, n * VERTICES as u64 * 32),
                count: VERTICES as u32,
            })
        })
        .collect();
    gpu.run(&draws)?;
    let near = |(&got, &want): (&u32, &u32)| {
        let whole = matches!(number, NumericFormat::Uint | NumericFormat::Sint);
        let [x, y] = [got, want].map(f32::from_bits);
        got == want || !whole && (x.is_nan() && y.is_nan() || (x - y).abs() <= 1e-6)
    };
    let left = words(&gpu.read(captured));
    for (n, got) in left.as_chunks::<8>().0.iter().enumerate() {
        let (shift, vertex) = (shifts[n / VERTICES], n % VERTICES);
        let want = attribute_at(f, each, &data[shift + offset + stride * vertex..]);
        let beside = [beside[vertex], vertex as u32];
        if !got.iter().zip(&want).all(near) || got[4..6] != beside {
            return Ok(Verdict::Fail(format!(
                "vertex {vertex} with the binding at {shift}: {got:x?}, not {want:x?}, {beside:x?}"
            )));
        }
    }
    Ok(Verdict::Pass)
}

fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks().0.iter();
    words.map(|&w| u32::from_le_bytes(w)).collect()
}

fn attribute_at(f: &FormatDesc, each: usize, bytes: &[u8]) -> [u32; 4] {
    let number = f.components[0].numeric_format;
    let one = match number {
        NumericFormat::Uint | NumericFormat::Sint => 1,
        _ => 1.0f32.to_bits(),
    };
    let mut out = [0, 0, 0, one];
    for (c, raw) in f.components.iter().zip(bytes.chunks_exact(each)) {
        let raw = raw.iter().rev().fold(0, |x, &b| x << 8 | u32::from(b));
        let unused = 32 - 8 * each as u32;
        let signed = ((raw << unused) as i32) >> unused;
        let most = (u32::MAX >> unused) as f32;
        let half = (u32::MAX >> unused >> 1) as f32;
        out[c.name as usize] = match number {
            NumericFormat::Unorm => (raw as f32 / most).to_bits(),
            NumericFormat::Snorm => (signed as f32 / half).max(-1.0).to_bits(),
            NumericFormat::Uscaled => (raw as f32).to_bits(),
            NumericFormat::Sscaled => (signed as f32).to_bits(),
            NumericFormat::Sint => signed as u32,
            NumericFormat::Sfloat if each == 2 => half_to_f32(raw as u16),
            _ => raw,
        };
    }
    out
}

fn half_to_f32(h: u16) -> u32 {
    let sign = u32::from(h & 0x8000) << 16;
    let (exponent, fraction) = (u32::from(h >> 10 & 0x1f), u32::from(h & 0x3ff));
    match exponent {
        0 => sign | (fraction as f32 / (1u32 << 24) as f32).to_bits(),
        31 => sign | 0x7f80_0000 | fraction << 13,
        _ => sign | (exponent + 112) << 23 | fraction << 13,
    }
}
