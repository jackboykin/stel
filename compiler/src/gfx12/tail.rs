use alloc::format;
use alloc::vec::Vec;

use crate::WaveSize;
use crate::gfx12::encode::{
    Asm, EXP_DUAL_SRC_BLEND0, EXP_DUAL_SRC_BLEND1, EXP_MRT0, EXP_MRTZ, Vop3Mods,
};
use crate::gfx12::inst::{Dst, Src, VCC_HI};
use crate::gfx12::isa_defs::Op;
use crate::record::{CompileError, ExportFormat, MAX_COLOR_TARGETS, PixelTail, PixelTailKey};

/// Compile a format-matched GFX12 pixel export tail (`aco_select_ps_epilog.cpp` rules).
///
/// Expects colour slot `i` in `v[4*i .. 4*i+4]` (dual-source second source in
/// `v[4..8]`), optional `FragDepth` in `v[key.z_vgpr]` and `SampleMask` in
/// `v[key.z_vgpr + 1]`.
pub fn emit_pixel_tail(key: &PixelTailKey) -> Result<PixelTail, CompileError> {
    let mut asm = Asm::new();
    let z_end = key.z_vgpr + if key.writes_mask { 2 } else { 1 };
    let mut max_vgpr = if key.writes_depth || key.writes_mask {
        z_end as u32
    } else {
        1
    };

    struct PackedMrt {
        target: u8,
        vsrcs: [u8; 4],
        mask: u8,
    }
    let mut mrts: Vec<PackedMrt> = Vec::new();

    let pack_slot =
        |asm: &mut Asm, max_vgpr: &mut u32, slot: usize, first: u8| -> Option<([u8; 4], u8)> {
            let fmt = key.formats[slot];
            let v = [first, first + 1, first + 2, first + 3];
            let read = match fmt {
                ExportFormat::Zero => return None,
                ExportFormat::R32 => 1,
                ExportFormat::Gr32 => 2,
                _ => 4,
            };
            *max_vgpr = (*max_vgpr).max(u32::from(first) + read);
            let narrow = [key.int8_mask, key.int10_mask].map(|m| m >> slot & 1 != 0);
            let signed = fmt == ExportFormat::Sint16Abgr;
            if (signed || fmt == ExportFormat::Uint16Abgr) && narrow != [false; 2] {
                for (c, vc) in v.into_iter().enumerate() {
                    let bits = match narrow {
                        [_, true] if c == 3 => 2,
                        [true, _] => 8,
                        _ => 10,
                    };
                    let most = |bits: u32| (1u32 << bits) - 1;
                    if signed {
                        let most = most(bits - 1);
                        asm.vop2(Op::VMinI32, vc, Src::imm_u32(most), vc);
                        asm.vop2(Op::VMaxI32, vc, Src::imm_u32(!most), vc);
                    } else {
                        asm.vop2(Op::VMinU32, vc, Src::imm_u32(most(bits)), vc);
                    }
                }
            }
            let pack = match fmt {
                ExportFormat::Zero | ExportFormat::R32 => return Some(([v[0], 0, 0, 0], 0x1)),
                ExportFormat::Gr32 => return Some(([v[0], v[1], 0, 0], 0x3)),
                // GFX10+ 32_AR puts A in channel 1 with mask 0x3 (`aco_select_ps_epilog.cpp:166`).
                ExportFormat::Ar32 => return Some(([v[0], v[3], 0, 0], 0x3)),
                ExportFormat::Abgr32 => return Some((v, 0xf)),
                ExportFormat::Fp16Abgr => {
                    for (to, k) in [(v[0], 0), (v[1], 2)] {
                        asm.vop2(Op::VCvtPkRtzF16F32, to, Src::Vgpr(v[k]), v[k + 1]);
                    }
                    return Some(([v[0], v[1], 0, 0], 0x3));
                }
                ExportFormat::Unorm16Abgr => Op::VCvtPkNormU16F32,
                ExportFormat::Snorm16Abgr => Op::VCvtPkNormI16F32,
                ExportFormat::Uint16Abgr => Op::VCvtPkU16U32,
                ExportFormat::Sint16Abgr => Op::VCvtPkI16I32,
            };
            for (to, k) in [(v[0], 0), (v[1], 2)] {
                let two = [Src::Vgpr(v[k]), Src::Vgpr(v[k + 1]), Src::imm_u32(0)];
                asm.vop3(pack, Dst::Vgpr(to), two, Vop3Mods::default());
            }
            Some(([v[0], v[1], 0, 0], 0x3))
        };

    if key.dual_src {
        if let Some((v0, m0)) = pack_slot(&mut asm, &mut max_vgpr, 0, 0)
            && let Some((v1, m1)) = pack_slot(&mut asm, &mut max_vgpr, 0, 4)
        {
            // The card takes two sources by pairs of lanes: the first
            // target holds both sources of a pair's even lane, in its even
            // and its odd lane, and the second both of the odd lane
            // (`p_dual_src_export_gfx11`). So each pair swaps the first
            // source's odd lane with the second's even one, with whole quads
            // on, as a lane that is not covered takes its share too.
            const NEIGHBOUR: u8 = 0b10_11_00_01;
            let free = z_end.max(8);
            let n = m0.count_ones() as usize;
            max_vgpr = max_vgpr.max(free as u32 + n as u32);
            let mut firsts = [0u8; 4];
            asm.sop1(Op::SMovB32, Dst::Sgpr(VCC_HI), Src::EXEC);
            asm.sop1(Op::SWqmB32, Dst::EXEC, Src::EXEC);
            asm.sop1(Op::SMovB32, Dst::VCC, Src::imm_u32(0x5555_5555));
            for k in 0..n {
                firsts[k] = free + k as u8;
                asm.vop2_dpp(Op::VCndmaskB32, firsts[k], v1[k], v0[k], NEIGHBOUR);
            }
            asm.sop1(Op::SMovB32, Dst::VCC, Src::imm_u32(0xaaaa_aaaa));
            for k in 0..n {
                asm.vop2_dpp(Op::VCndmaskB32, v1[k], v0[k], v1[k], NEIGHBOUR);
            }
            asm.sop1(Op::SMovB32, Dst::EXEC, Src::Sgpr(VCC_HI));
            mrts.push(PackedMrt {
                target: EXP_DUAL_SRC_BLEND0,
                vsrcs: firsts,
                mask: m0,
            });
            mrts.push(PackedMrt {
                target: EXP_DUAL_SRC_BLEND1,
                vsrcs: v1,
                mask: m1,
            });
        }
    } else {
        // The card counts the targets that have a format: an export names
        // its target's place among them (`ac_nir_lower_ps_late.c`,
        // `compacted_mrt_index`).
        let mut place = 0u8;
        for slot in 0..MAX_COLOR_TARGETS {
            let target = EXP_MRT0 + place;
            place += u8::from(key.formats[slot] != ExportFormat::Zero);
            if (key.written_mask & (1u8 << slot)) == 0 {
                continue;
            }
            if let Some((vsrcs, mask)) = pack_slot(&mut asm, &mut max_vgpr, slot, 4 * slot as u8) {
                mrts.push(PackedMrt {
                    target,
                    vsrcs,
                    mask,
                });
            }
        }
    }

    // One sample takes no mask: a cleared bit 0 kills the fragment
    // (`lower_1bit_sample_mask_to_discard`).
    let mask = key.z_vgpr + 1;
    if key.writes_mask && key.mask_kills {
        let bit = max_vgpr as u8;
        max_vgpr += 1;
        asm.vop2(Op::VAndB32, bit, Src::imm_u32(1), mask);
        asm.vop3(
            Op::VCmpNeU32,
            Dst::VCC,
            [Src::Vgpr(bit), Src::imm_u32(0), Src::imm_u32(0)],
            Vop3Mods::default(),
        );
        asm.sop2(Op::SAndB32, Dst::EXEC, Src::EXEC, Src::VCC);
    }

    // `MRTZ` is (depth, stencil, sample mask, alpha of the first target), all
    // 32-bit (`ac_get_spi_shader_z_format`).
    let z = [
        key.writes_depth.then_some(key.z_vgpr),
        None,
        (key.writes_mask && !key.mask_kills).then_some(mask),
        (key.mrtz_alpha && key.written_mask & 1 != 0).then_some(3),
    ];
    let exports_z = z.iter().any(Option::is_some);
    if exports_z {
        let channels = z
            .iter()
            .enumerate()
            .fold(0, |m, (c, v)| m | (v.is_some() as u8) << c);
        let done = mrts.is_empty();
        asm.exp(EXP_MRTZ, z.map(|v| v.unwrap_or(0)), channels, done);
    }

    if mrts.is_empty() && !exports_z {
        // GFX11+ null export: `exp mrt0 off, off, off, off done`.
        asm.exp(EXP_MRT0, [0, 0, 0, 0], 0x0, true);
    } else {
        let last = mrts.len().saturating_sub(1);
        for (i, m) in mrts.iter().enumerate() {
            asm.exp(m.target, m.vsrcs, m.mask, i == last);
        }
    }

    asm.sopp(Op::SEndpgm, 0);
    let (code, exec_size) = asm
        .settle(WaveSize::W32)
        .and_then(|()| asm.finish())
        .map_err(|err| CompileError::new(format!("gfx12 pixel tail assembly failed: {err}")))?;

    Ok(PixelTail {
        code,
        exec_size,
        num_vgprs: max_vgpr,
    })
}
