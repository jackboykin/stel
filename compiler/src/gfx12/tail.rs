use alloc::format;
use alloc::vec::Vec;

use crate::gfx12::encode::{
    Asm, EXP_DUAL_SRC_BLEND0, EXP_DUAL_SRC_BLEND1, EXP_MRT0, EXP_MRTZ, Sdst, Src, Vop3Mods,
    WAIT_ALU_VA_VCC_0,
};
use crate::gfx12::isa_defs as d;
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

    let pack_slot = |asm: &mut Asm,
                     max_vgpr: &mut u32,
                     slot_vgpr: u8,
                     fmt: ExportFormat,
                     is_int8: bool,
                     is_int10: bool|
     -> Option<([u8; 4], u8)> {
        let v = [slot_vgpr, slot_vgpr + 1, slot_vgpr + 2, slot_vgpr + 3];
        match fmt {
            ExportFormat::Zero => None,
            ExportFormat::R32 => {
                *max_vgpr = (*max_vgpr).max(v[0] as u32 + 1);
                Some(([v[0], 0, 0, 0], 0x1))
            }
            ExportFormat::Gr32 => {
                *max_vgpr = (*max_vgpr).max(v[1] as u32 + 1);
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Ar32 => {
                // GFX10+ 32_AR puts A in channel 1 with mask 0x3 (`aco_select_ps_epilog.cpp:166`).
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                Some(([v[0], v[3], 0, 0], 0x3))
            }
            ExportFormat::Fp16Abgr => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                asm.vop2(d::OP_V_CVT_PK_RTZ_F16_F32, v[0], Src::Vgpr(v[0]), v[1]);
                asm.vop2(d::OP_V_CVT_PK_RTZ_F16_F32, v[1], Src::Vgpr(v[2]), v[3]);
                // GFX11+ compressed 16-bit exports use enabled_mask = 0x3 (no COMPR bit).
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Unorm16Abgr => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                asm.vop3(
                    d::OP_V_CVT_PK_NORM_U16_F32,
                    v[0],
                    Src::Vgpr(v[0]),
                    Src::Vgpr(v[1]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                asm.vop3(
                    d::OP_V_CVT_PK_NORM_U16_F32,
                    v[1],
                    Src::Vgpr(v[2]),
                    Src::Vgpr(v[3]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Snorm16Abgr => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                asm.vop3(
                    d::OP_V_CVT_PK_NORM_I16_F32,
                    v[0],
                    Src::Vgpr(v[0]),
                    Src::Vgpr(v[1]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                asm.vop3(
                    d::OP_V_CVT_PK_NORM_I16_F32,
                    v[1],
                    Src::Vgpr(v[2]),
                    Src::Vgpr(v[3]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Uint16Abgr => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                if is_int8 || is_int10 {
                    let max_rgb = if is_int8 { 255u32 } else { 1023u32 };
                    for (ci, &vc) in v.iter().enumerate() {
                        let lim = if ci == 3 && is_int10 { 3 } else { max_rgb };
                        asm.vop2(d::OP_V_MIN_U32, vc, Src::imm_u32(lim), vc);
                    }
                }
                asm.vop3(
                    d::OP_V_CVT_PK_U16_U32,
                    v[0],
                    Src::Vgpr(v[0]),
                    Src::Vgpr(v[1]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                asm.vop3(
                    d::OP_V_CVT_PK_U16_U32,
                    v[1],
                    Src::Vgpr(v[2]),
                    Src::Vgpr(v[3]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Sint16Abgr => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                if is_int8 || is_int10 {
                    let (min_rgb, max_rgb) = if is_int8 {
                        (-128i32, 127i32)
                    } else {
                        (-512i32, 511i32)
                    };
                    for (ci, &vc) in v.iter().enumerate() {
                        let (lo, hi) = if ci == 3 && is_int10 {
                            (-2i32, 1i32)
                        } else {
                            (min_rgb, max_rgb)
                        };
                        asm.vop2(d::OP_V_MIN_I32, vc, Src::imm_u32(hi as u32), vc);
                        asm.vop2(d::OP_V_MAX_I32, vc, Src::imm_u32(lo as u32), vc);
                    }
                }
                asm.vop3(
                    d::OP_V_CVT_PK_I16_I32,
                    v[0],
                    Src::Vgpr(v[0]),
                    Src::Vgpr(v[1]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                asm.vop3(
                    d::OP_V_CVT_PK_I16_I32,
                    v[1],
                    Src::Vgpr(v[2]),
                    Src::Vgpr(v[3]),
                    Src::imm_u32(0),
                    Vop3Mods::default(),
                );
                Some(([v[0], v[1], 0, 0], 0x3))
            }
            ExportFormat::Abgr32 => {
                *max_vgpr = (*max_vgpr).max(v[3] as u32 + 1);
                Some((v, 0xf))
            }
        }
    };

    if key.dual_src {
        let fmt = key.formats[0];
        let is_i8 = (key.int8_mask & 1) != 0;
        let is_i10 = (key.int10_mask & 1) != 0;
        if let Some((v0, m0)) = pack_slot(&mut asm, &mut max_vgpr, 0, fmt, is_i8, is_i10)
            && let Some((v1, m1)) = pack_slot(&mut asm, &mut max_vgpr, 4, fmt, is_i8, is_i10)
        {
            // The card takes two sources by pairs of lanes: the first
            // target holds both sources of a pair's even lane, in its even
            // and its odd lane, and the second both of the odd lane
            // (`p_dual_src_export_gfx11`). So each pair swaps the first
            // source's odd lane with the second's even one.
            const NEIGHBOUR: u8 = 0b10_11_00_01;
            let free = z_end.max(8);
            let n = m0.count_ones() as usize;
            max_vgpr = max_vgpr.max(free as u32 + n as u32);
            let mut firsts = [0u8; 4];
            asm.sop1(d::OP_S_MOV_B32, Sdst::VccLo, Src::imm_u32(0x5555_5555));
            for k in 0..n {
                firsts[k] = free + k as u8;
                asm.vop2_dpp(d::OP_V_CNDMASK_B32, firsts[k], v1[k], v0[k], NEIGHBOUR);
            }
            asm.sop1(d::OP_S_MOV_B32, Sdst::VccLo, Src::imm_u32(0xaaaa_aaaa));
            for k in 0..n {
                asm.vop2_dpp(d::OP_V_CNDMASK_B32, v1[k], v0[k], v1[k], NEIGHBOUR);
            }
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
            let fmt = key.formats[slot];
            let target = EXP_MRT0 + place;
            place += u8::from(fmt != ExportFormat::Zero);
            if (key.written_mask & (1u8 << slot)) == 0 {
                continue;
            }
            let is_i8 = ((key.int8_mask >> slot) & 1) != 0;
            let is_i10 = ((key.int10_mask >> slot) & 1) != 0;
            if let Some((vsrcs, mask)) = pack_slot(
                &mut asm,
                &mut max_vgpr,
                (slot * 4) as u8,
                fmt,
                is_i8,
                is_i10,
            ) {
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
        asm.vop2(d::OP_V_AND_B32, bit, Src::imm_u32(1), mask);
        asm.vop3(
            d::OP_V_CMP_NE_U32,
            Sdst::VccLo.enc() as u8,
            Src::Vgpr(bit),
            Src::imm_u32(0),
            Src::imm_u32(0),
            Vop3Mods::default(),
        );
        asm.sopp(d::OP_S_WAIT_ALU, WAIT_ALU_VA_VCC_0);
        asm.sop2(d::OP_S_AND_B32, Sdst::ExecLo, Src::ExecLo, Src::VccLo);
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
        asm.exp(EXP_MRTZ, z.map(|v| v.unwrap_or(0)), channels, done, false);
    }

    if mrts.is_empty() && !exports_z {
        // GFX11+ null export: `exp mrt0 off, off, off, off done`.
        asm.exp(EXP_MRT0, [0, 0, 0, 0], 0x0, true, false);
    } else {
        let last = mrts.len().saturating_sub(1);
        for (i, m) in mrts.iter().enumerate() {
            asm.exp(m.target, m.vsrcs, m.mask, i == last, false);
        }
    }

    asm.sopp(d::OP_S_ENDPGM, 0);
    let (code, exec_size) = asm
        .finish()
        .map_err(|err| CompileError::new(format!("gfx12 pixel tail assembly failed: {err}")))?;

    Ok(PixelTail {
        code,
        exec_size,
        num_vgprs: max_vgpr,
    })
}
