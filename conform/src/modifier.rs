use std::collections::HashSet;

use stel_vk_defs::{
    FORMATS, FormatDesc, VK_FORMAT_FEATURE_TRANSFER_DST_BIT, VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TYPE_2D, VkBufferImageCopy, VkExtent3D, VkImageAspectFlags, VkImageSubresourceLayers,
    VkOffset3D, VkSubresourceLayout,
};

use crate::image::{Plane, colour, planar, planes, short, tile};
use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, Image, ImageDesc, Shared};
use crate::{Listed, Verdict};

fn offered(gpu: &Gpu, f: &FormatDesc) -> Vec<u64> {
    let both = VK_FORMAT_FEATURE_TRANSFER_SRC_BIT | VK_FORMAT_FEATURE_TRANSFER_DST_BIT;
    let each = gpu.modifiers(f.format).into_iter();
    let copies = each.filter(|m| m.drmFormatModifierTilingFeatures & both == both);
    copies.map(|m| m.drmFormatModifier).collect()
}

/// The extents a format is shared in: `EACH`'s, one texel, and for a
/// colour format those of `image::sweep` that cross a layout: a linear row
/// just past 256 bytes and a level past a tile's edge both ways.
fn extents(f: &FormatDesc) -> Vec<[u32; 2]> {
    let bytes = u32::from(f.block_size);
    let t = tile(bytes);
    match planar(f) {
        true => vec![[21, 13], [1, 1]],
        false => vec![[21, 13], [1, 1], [256 / bytes + 1, 3], [t[0] + 1, t[1] + 1]],
    }
}

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    let mut l = Listed::default();
    if !gpu.sharing() {
        l.unoffered("the device does not share images".into());
        return l;
    }
    let mut swept = HashSet::new();
    for f in FORMATS.iter().filter(|f| colour(f) || planar(f)) {
        let all = offered(gpu, f);
        if all.is_empty() {
            l.unoffered(format!("{}: no modifier that copies both ways", f.name));
            continue;
        }
        let class = (planar(f).then_some(f.format), f.block_size);
        let mut lists: Vec<Vec<u64>> = all.iter().map(|&m| vec![m]).collect();
        if all.len() > 1 {
            lists.push(all.clone());
            lists.push(all.iter().rev().copied().collect());
        }
        for (k, extent) in extents(f).into_iter().enumerate() {
            if k > 0 && !swept.insert((class, k)) {
                continue;
            }
            for list in lists.iter().filter(|list| k == 0 || list.len() == 1) {
                let from: Vec<String> = list.iter().map(|m| format!("{m:#x}")).collect();
                let from = from.join("+");
                let name = format!("{}.{from}.{}x{}", short(f), extent[0], extent[1]);
                let seed = crate::seed::hash(&name);
                let list = list.clone();
                l.case(name, move |gpu| case(gpu, seed, f, &list, extent));
            }
        }
    }
    l
}

fn case(
    gpu: &mut Gpu,
    seed: u64,
    f: &FormatDesc,
    list: &[u64],
    extent: [u32; 2],
) -> Result<Verdict, String> {
    let mut s = Seed::new(seed);
    let planes = planes(f)?;
    let step = planes
        .iter()
        .fold(1, |a, p| a.max(p.divisor[0]).max(p.divisor[1]));
    let [width, height] = extent.map(|e| e.next_multiple_of(step));
    let desc = ImageDesc {
        format: f.format,
        kind: VK_IMAGE_TYPE_2D,
        tiling: VK_IMAGE_TILING_LINEAR,
        extent: [width, height, 1],
        levels: 1,
        layers: 1,
    };
    let named: Vec<String> = list.iter().map(|m| format!("{m:#x}")).collect();
    let what = format!("{} {width}x{height} from [{}]", f.name, named.join(", "));
    let made = gpu.shared(&desc, Shared::Listed(list), None);
    let first = made.map_err(|why| format!("{why}, making {what}"))?;
    let m = gpu.modifier(first)?;
    if !list.contains(&m) {
        return Ok(Verdict::Fail(format!("{what}: took {m:#x}, not listed")));
    }
    let modifiers = gpu.modifiers(f.format);
    let props = modifiers.iter().find(|p| p.drmFormatModifier == m);
    let count = props.map_or(0, |p| p.drmFormatModifierPlaneCount);
    let stated: Vec<VkSubresourceLayout> = (0..count)
        .map(|k| {
            let l = gpu.layout(first, VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT << k, 0, 0);
            VkSubresourceLayout {
                offset: l.offset,
                size: 0,
                rowPitch: l.rowPitch,
                arrayPitch: 0,
                depthPitch: 0,
            }
        })
        .collect();
    let what = format!("{what}, taking {m:#x} laid out {:?}", told(&stated));
    let made = gpu.shared(&desc, Shared::Stated(m, &stated), Some(first));
    let whole = made.map_err(|why| format!("{why}, importing {what}"))?;
    let alone = planar(f) && stated.len() == planes.len();
    let mut ones: Vec<Image> = Vec::new();
    for (p, l) in planes.iter().zip(&stated).filter(|_| alone) {
        let one = ImageDesc {
            format: p.format,
            extent: extent_of(&desc, p),
            ..desc
        };
        let made = gpu.shared(
            &one,
            Shared::Stated(m, core::slice::from_ref(l)),
            Some(first),
        );
        ones.push(made.map_err(|why| format!("{why}, importing a plane of {what}"))?);
    }

    struct ReadbackCheck {
        buffer: Buffer,
        expected: Vec<u8>,
        label: String,
    }
    let mut record: Vec<Command> = Vec::new();
    let mut checks: Vec<ReadbackCheck> = Vec::new();
    for (k, p) in planes.iter().enumerate() {
        let e = extent_of(&desc, p);
        let bytes = e[0] as usize * e[1] as usize * p.block;
        let (written, rewritten) = (s.bytes(bytes), s.bytes(bytes));
        let to = |from: Buffer, image: Image, aspect| Command::ToImage {
            from,
            to: image,
            regions: vec![region(aspect, e)],
        };
        let back = |image: Image, aspect, to: Buffer| Command::ToBuffer {
            from: image,
            to,
            regions: vec![region(aspect, e)],
        };
        let x = gpu.buffer(bytes)?;
        gpu.write(x, &written);
        record.push(to(x, first, p.aspect));
        let y = gpu.buffer(bytes)?;
        record.push(back(whole, p.aspect, y));
        checks.push(ReadbackCheck {
            buffer: y,
            expected: written.clone(),
            label: format!("plane {k} read whole"),
        });
        if let Some(one) = ones.get(k) {
            let z = gpu.buffer(bytes)?;
            record.push(back(*one, VK_IMAGE_ASPECT_COLOR_BIT, z));
            checks.push(ReadbackCheck {
                buffer: z,
                expected: written,
                label: format!("plane {k} read alone"),
            });
        }
        let w = gpu.buffer(bytes)?;
        gpu.write(w, &rewritten);
        record.push(to(w, whole, p.aspect));
        let v = gpu.buffer(bytes)?;
        record.push(back(first, p.aspect, v));
        checks.push(ReadbackCheck {
            buffer: v,
            expected: rewritten,
            label: format!("plane {k} written whole"),
        });
    }
    gpu.run(&record)
        .map_err(|why| format!("{why}, copying through {what}"))?;
    for ReadbackCheck {
        buffer: b,
        expected: want,
        label: how,
    } in checks
    {
        let got = gpu.read(b);
        if let Some(at) = got.iter().zip(&want).position(|(g, w)| g != w) {
            let wrong = got.iter().zip(&want).filter(|(g, w)| g != w).count();
            return Ok(Verdict::Fail(format!(
                "{what}: {how}, {wrong} bytes wrong, the first at {at} ({:#04x}, not {:#04x})",
                got[at], want[at]
            )));
        }
    }
    Ok(Verdict::Pass)
}

fn extent_of(d: &ImageDesc, p: &Plane) -> [u32; 3] {
    [d.extent[0] / p.divisor[0], d.extent[1] / p.divisor[1], 1]
}

fn region(aspect: VkImageAspectFlags, [width, height, depth]: [u32; 3]) -> VkBufferImageCopy {
    VkBufferImageCopy {
        bufferOffset: 0,
        bufferRowLength: 0,
        bufferImageHeight: 0,
        imageSubresource: VkImageSubresourceLayers {
            aspectMask: aspect,
            mipLevel: 0,
            baseArrayLayer: 0,
            layerCount: 1,
        },
        imageOffset: VkOffset3D { x: 0, y: 0, z: 0 },
        imageExtent: VkExtent3D {
            width,
            height,
            depth,
        },
    }
}

fn told(planes: &[VkSubresourceLayout]) -> Vec<(u64, u64)> {
    planes.iter().map(|l| (l.offset, l.rowPitch)).collect()
}
