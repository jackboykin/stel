use stel_vk_defs::{
    FORMATS, FormatDesc, VK_FORMAT_FEATURE_TRANSFER_DST_BIT, VK_FORMAT_FEATURE_TRANSFER_SRC_BIT,
    VK_IMAGE_ASPECT_COLOR_BIT, VK_IMAGE_ASPECT_MEMORY_PLANE_0_BIT_EXT, VK_IMAGE_TILING_LINEAR,
    VK_IMAGE_TYPE_2D, VkBufferImageCopy, VkExtent3D, VkImageAspectFlags, VkImageSubresourceLayers,
    VkOffset3D, VkSubresourceLayout,
};

use crate::Verdict;
use crate::image::{Plane, colour, planar, planes};
use crate::seed::Seed;
use crate::vk::{Buffer, Command, Gpu, Image, ImageDesc, Shared};

/// Long enough for a row to cross a 64 KiB tile of single-byte texels.
const LONGEST: u64 = 640;
const MOST_TEXELS: u64 = 1 << 17;

pub(crate) fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    if !gpu.sharing() {
        return Ok(Verdict::Skip("the device does not share images".into()));
    }
    let both = VK_FORMAT_FEATURE_TRANSFER_SRC_BIT | VK_FORMAT_FEATURE_TRANSFER_DST_BIT;
    let offered = |f: &FormatDesc| -> Vec<u64> {
        let each = gpu.modifiers(f.format).into_iter();
        let copies = each.filter(|m| m.drmFormatModifierTilingFeatures & both == both);
        copies.map(|m| m.drmFormatModifier).collect()
    };
    let shareable = |f: &&FormatDesc| (colour(f) || planar(f)) && !offered(f).is_empty();
    let pool: Vec<&FormatDesc> = FORMATS.iter().filter(shareable).collect();
    if pool.is_empty() {
        return Ok(Verdict::Skip("no format is shared by modifier".into()));
    }
    let mut s = Seed::new(seed);
    let f = pool[s.below(pool.len() as u64) as usize];
    let list = listed(&mut s, offered(f));
    let planes = planes(f)?;
    let step = planes
        .iter()
        .fold(1, |a, p| a.max(p.divisor[0]).max(p.divisor[1]));
    let width = s.edge(LONGEST) + 1;
    let height = s.edge(LONGEST.min(MOST_TEXELS / width)) + 1;
    let [width, height] = [width, height].map(|e| (e as u32).next_multiple_of(step));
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
    let made = gpu.shared(&desc, Shared::Listed(&list), None);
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

fn listed(s: &mut Seed, mut offered: Vec<u64>) -> Vec<u64> {
    let mut list = Vec::new();
    while !offered.is_empty() {
        let m = offered.swap_remove(s.below(offered.len() as u64) as usize);
        if list.is_empty() || s.below(2) == 0 {
            list.push(m);
        }
    }
    list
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
