//! The queue preamble: state no Vulkan command can change, written once when
//! a queue is created, before its first submission.
//!
//! The queue is a user queue whose registers the firmware shadows in the
//! queue's own memory, so state written once stays for the queue's life, as
//! radeonsi relies on for gfx12 user queues (`si_init_cp_reg_shadowing`
//! sends its preamble once). The preamble is a list of parts, each a
//! function appending packets; graphics and compute each add theirs to
//! `PARTS`. A part writes only registers the draw and dispatch paths never
//! write, so what it sets holds for every submission.

use stel_core::error::{Error, ErrorKind};
use stel_core::gc::v12_0_cb_defs as e;
use stel_core::platform::field_set;
use stel_core::pm4::Pm4Builder;
use stel_core::pm4_defs::{
    PACKET3_CONTEXT_CONTROL, PACKET3_EVENT_WRITE, PACKET3_SET_CONTEXT_REG, PACKET3_SET_SH_REG,
    PACKET3_SET_SH_REG_INDEX, PACKET3_SET_UCONFIG_REG,
};
use stel_core::pm4_fields as f;
use stel_core::props::GcTopology;
use stel_core::reg::Field;

use crate::preamble_defs::{self as mesa, RegWrite};

pub(crate) struct Env {
    pub gc: GcTopology,
    pub rings_va: u64,
    /// The border colour table, 256 bytes aligned; zero is no table.
    pub borders_va: u64,
}

type Build = fn(&mut Vec<u32>, &Env) -> Result<(), Error>;

/// The parts, in order: register shadowing first, since it decides what the
/// firmware keeps of everything after it.
const PARTS: &[Build] = &[shadowing, graphics, compute, ge_rings];

pub(crate) fn build(env: &Env) -> Result<Vec<u32>, Error> {
    let mut words = Vec::new();
    for part in PARTS {
        part(&mut words, env)?;
    }
    Ok(words)
}

pub(crate) fn build_compute(borders_va: u64) -> Result<Vec<u32>, Error> {
    let mut words = Vec::new();
    set_regs(&mut words, &with_borders(mesa::COMPUTE.regs, borders_va))?;
    for &reg in mesa::COMPUTE.indexed {
        debug_assert!(!reg.name.is_empty());
        words.push(Pm4Builder::type3_header(PACKET3_SET_SH_REG, 2));
        words.push((reg.offset - f::SI_SH_REG_OFFSET) / 4);
        words.push(reg.value);
    }
    Ok(words)
}

/// Bytes of the attribute, position and primitive rings, laid out in that
/// order, each start 64 KiB aligned (the base registers hold va >> 16).
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rings {
    pub attribute_per_se: u32,
    pub pos_per_se: u32,
    pub prim_per_se: u32,
    pub pos_offset: u64,
    pub prim_offset: u64,
    pub bytes: u64,
}

/// The rings' sizes by mesa's rule (`ac_gpu_info.c`): the attribute ring 64
/// KiB aligned per shader engine; 16 bytes per position export and 4 per
/// primitive export, 32 aligned; the position and primitive rings hold one
/// share per pair of shader engines, each 64 KiB aligned.
pub(crate) fn rings(gc: &GcTopology) -> Rings {
    let (se, se2) = (
        gc.num_shader_engines as u64,
        (gc.num_shader_engines as u64).pow(2),
    );
    let attribute_per_se = mesa::ATTRIBUTE_RING_BYTES_PER_SE.next_multiple_of(64 << 10);
    let pos_per_se = (mesa::POS_RING_EXPORTS * 16).next_multiple_of(32);
    let prim_per_se = (mesa::PRIM_RING_EXPORTS * 4).next_multiple_of(32);
    let pos_offset = attribute_per_se as u64 * se;
    let prim_offset = pos_offset + (pos_per_se as u64 * se2).next_multiple_of(64 << 10);
    let bytes = prim_offset + (prim_per_se as u64 * se2).next_multiple_of(64 << 10);
    Rings {
        attribute_per_se,
        pos_per_se,
        prim_per_se,
        pos_offset,
        prim_offset,
        bytes,
    }
}

/// Register shadowing on: the firmware loads and saves every register class
/// through the queue's shadow memory, as radeonsi's gfx12 user queues ask
/// (`gfx12_init_gfx_preamble_state`; radv has no user queues).
fn shadowing(words: &mut Vec<u32>, _: &Env) -> Result<(), Error> {
    let on = |fields: &[(usize, Field)]| fields.iter().fold(0, |v, &(_, f)| f.set(v, 1));
    words.push(Pm4Builder::type3_header(PACKET3_CONTEXT_CONTROL, 2));
    words.push(on(&[
        f::PFP_CONTEXT_CONTROL_UPDATE_LOAD_ENABLES,
        f::PFP_CONTEXT_CONTROL_LOAD_PER_CONTEXT_STATE,
        f::PFP_CONTEXT_CONTROL_LOAD_CS_SH_REGS,
        f::PFP_CONTEXT_CONTROL_LOAD_GFX_SH_REGS,
        f::PFP_CONTEXT_CONTROL_LOAD_GLOBAL_UCONFIG,
    ]));
    words.push(on(&[
        f::PFP_CONTEXT_CONTROL_UPDATE_SHADOW_ENABLES,
        f::PFP_CONTEXT_CONTROL_SHADOW_PER_CONTEXT_STATE,
        f::PFP_CONTEXT_CONTROL_SHADOW_CS_SH_REGS,
        f::PFP_CONTEXT_CONTROL_SHADOW_GFX_SH_REGS,
        f::PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_UCONFIG,
        f::PFP_CONTEXT_CONTROL_SHADOW_GLOBAL_CONFIG,
    ]));
    Ok(())
}

/// radv's gfx12 graphics queue state, as mesa's own code emits it (the
/// generated table's registers), then the occlusion counters' layout over
/// this card's render backends. The table's raw packets are radv's: its
/// `CONTEXT_CONTROL` without shadowing (here `shadowing`), and that layout
/// for the backends mesa was run with.
fn graphics(words: &mut Vec<u32>, env: &Env) -> Result<(), Error> {
    set_regs(words, &with_borders(mesa::GRAPHICS.regs, env.borders_va))?;
    pixel_pipe_stat(words, env.gc.num_rb_pipes)
}

fn with_borders(regs: &[RegWrite], va: u64) -> Vec<RegWrite> {
    let mut regs = regs.to_vec();
    for reg in &mut regs {
        reg.value = match reg.name {
            "TA_BC_BASE_ADDR" | "TA_CS_BC_BASE_ADDR" => (va >> 8) as u32,
            "TA_BC_BASE_ADDR_HI" | "TA_CS_BC_BASE_ADDR_HI" => (va >> 40) as u32,
            _ => reg.value,
        };
    }
    regs
}

/// Occlusion counters: counter 0 of each render backend, `STRIDE(2)` apart,
/// all backends enabled (`gfx12_init_graphics_preamble_state`).
fn pixel_pipe_stat(words: &mut Vec<u32>, rbs: u32) -> Result<(), Error> {
    let (_, instances) = f::PFP_EVENT_WRITE_INSTANCE_ENABLE;
    let enable = 1u64.checked_shl(rbs).map_or(u64::MAX, |b| b - 1);
    if enable > (instances.mask() >> instances.shift()) as u64 {
        return Err(ErrorKind::Unsupported.at("render backends", 0u8, rbs));
    }
    let set = |v: u32, (_, f): (usize, Field), x: u32| field_set(v, f, x);
    words.push(Pm4Builder::type3_header(PACKET3_EVENT_WRITE, 3));
    words.push(set(
        set(0, f::PFP_EVENT_WRITE_EVENT_TYPE, e::PIXEL_PIPE_STAT_CONTROL),
        f::PFP_EVENT_WRITE_EVENT_INDEX,
        f::PFP_EVENT_WRITE_EVENT_INDEX_PIXEL_PIPE_STAT_CONTROL_OR_DUMP,
    ));
    let mut cntl = set(
        0,
        f::PFP_EVENT_WRITE_COUNTER_ID,
        f::PFP_EVENT_WRITE_COUNTER_ID_PIXEL_PIPE_OCCLUSION_COUNT_0,
    );
    // mesa's `PIXEL_PIPE_STATE_CNTL_STRIDE(2)`; AMD's table names no values.
    cntl = set(cntl, f::PFP_EVENT_WRITE_STRIDE, 2);
    words.push(set(cntl, f::PFP_EVENT_WRITE_INSTANCE_ENABLE, enable as u32));
    words.push(0);
    Ok(())
}

/// radv's gfx12 compute queue state (`gfx12_init_compute_preamble_state`):
/// active shader-engine CU masks, zeroed start offsets, and dispatch
/// interleave via `SET_SH_REG_INDEX`.
fn compute(words: &mut Vec<u32>, env: &Env) -> Result<(), Error> {
    set_regs(words, &with_borders(mesa::COMPUTE.regs, env.borders_va))?;
    for &reg in mesa::COMPUTE.indexed {
        debug_assert!(!reg.name.is_empty());
        words.push(Pm4Builder::type3_header(PACKET3_SET_SH_REG_INDEX, 2));
        words.push(field_set(
            (reg.offset - f::SI_SH_REG_OFFSET) / 4,
            f::PFP_SET_SH_REG_INDEX_INDEX.1,
            reg.index,
        ));
        words.push(reg.value);
    }
    Ok(())
}

/// The attribute, position and primitive rings at `env.rings_va`, sized by
/// `rings`: mesa's register values (`ac_emit_cp_gfx11_ge_rings`) with the
/// addresses and sizes made this queue's. When one of the four position and
/// primitive ring registers is written, all four must be.
///
/// Mesa follows the rings, on new enough pfp firmware, with
/// `UPDATE_DB_SUMMARIZER_TIMEOUT`: a longer hiz summarizer timeout that
/// mitigates a hang of radv's hiz workaround (mesa sends 0 when that
/// workaround is off). The driver uses no hiz, so the packet is left
/// out; it comes back with hiz.
fn ge_rings(words: &mut Vec<u32>, env: &Env) -> Result<(), Error> {
    let r = rings(&env.gc);
    let va = env.rings_va;
    let mut regs = mesa::GE_RINGS.regs.to_vec();
    for reg in &mut regs {
        let size = |f: Field, x: u32| field_set(reg.value, f, x);
        reg.value = match reg.name {
            "SPI_ATTRIBUTE_RING_BASE" => (va >> 16) as u32,
            "SPI_ATTRIBUTE_RING_SIZE" => size(
                e::SPI_ATTRIBUTE_RING_SIZE_MEM_SIZE,
                (r.attribute_per_se >> 16) - 1,
            ),
            "GE_POS_RING_BASE" => ((va + r.pos_offset) >> 16) as u32,
            "GE_POS_RING_SIZE" => size(e::GE_POS_RING_SIZE_MEM_SIZE, r.pos_per_se >> 5),
            "GE_PRIM_RING_BASE" => ((va + r.prim_offset) >> 16) as u32,
            "GE_PRIM_RING_SIZE" => size(e::GE_PRIM_RING_SIZE_MEM_SIZE, r.prim_per_se >> 5),
            _ => reg.value,
        };
    }
    set_regs(words, &regs)
}

#[derive(Clone, Copy)]
struct RegSpace {
    packet: u32,
    start: u32,
    end: u32,
}

/// The register spaces, by byte offset: the packet that writes each, and
/// the space's first byte (`sid.h`).
const SPACES: [RegSpace; 3] = [
    RegSpace {
        packet: PACKET3_SET_SH_REG,
        start: f::SI_SH_REG_OFFSET,
        end: f::SI_SH_REG_END,
    },
    RegSpace {
        packet: PACKET3_SET_CONTEXT_REG,
        start: f::SI_CONTEXT_REG_OFFSET,
        end: f::SI_CONTEXT_REG_END,
    },
    RegSpace {
        packet: PACKET3_SET_UCONFIG_REG,
        start: f::CIK_UCONFIG_REG_OFFSET,
        end: f::CIK_UCONFIG_REG_END,
    },
];

pub(crate) fn set_regs(words: &mut Vec<u32>, regs: &[RegWrite]) -> Result<(), Error> {
    let mut i = 0;
    while i < regs.len() {
        let at = regs[i].offset;
        let space = SPACES
            .iter()
            .find(|s| (s.start..s.end).contains(&at))
            .ok_or(ErrorKind::InvalidArgument.at("register outside every space", 0u8, at))?;
        let mut n = 1;
        while regs
            .get(i + n)
            .is_some_and(|r| r.offset == at + 4 * n as u32)
        {
            n += 1;
        }
        words.push(Pm4Builder::type3_header(space.packet, 1 + n));
        words.push((at - space.start) / 4);
        words.extend(regs[i..i + n].iter().map(|r| r.value));
        i += n;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::testing::{navi48, packets};

    fn decode(words: &[u32]) -> (HashMap<u32, u32>, Vec<Vec<u32>>) {
        let (mut regs, mut other) = (HashMap::new(), Vec::new());
        for pkt in packets(words) {
            match SPACES.iter().find(|s| s.packet == pkt.op) {
                Some(space) => {
                    let at = space.start + 4 * pkt.body[0];
                    for (k, &v) in pkt.body[1..].iter().enumerate() {
                        assert!(regs.insert(at + 4 * k as u32, v).is_none(), "written twice");
                    }
                }
                None => other.push([&[pkt.header], pkt.body].concat()),
            }
        }
        (regs, other)
    }

    /// For navi 48 (whose discovery table gives the 4 shader engines and 16
    /// render backends mesa's preamble was run with) and rings where mesa
    /// put them, every register mesa's queue setup writes, ge rings
    /// included, is written with mesa's value, and the occlusion counters'
    /// layout is mesa's packet; nothing else is written but shadowing.
    #[test]
    fn the_preamble_is_what_mesa_emits_for_the_card() {
        let gc = navi48().gc;
        assert_eq!(
            (gc.num_shader_engines, gc.num_rb_pipes),
            (mesa::SHADER_ENGINES, mesa::RENDER_BACKENDS)
        );
        let words = build(&Env {
            gc,
            rings_va: mesa::RING_VA,
            borders_va: 0,
        })
        .unwrap();
        let (regs, other) = decode(&words);
        let expect: Vec<_> = mesa::GRAPHICS
            .regs
            .iter()
            .chain(mesa::COMPUTE.regs)
            .chain(mesa::GE_RINGS.regs)
            .collect();
        for &&reg in &expect {
            assert_eq!(regs.get(&reg.offset), Some(&reg.value), "{}", reg.name);
        }
        assert_eq!(regs.len(), expect.len());
        assert_eq!(other.len(), 2 + mesa::COMPUTE.indexed.len());
        assert_eq!(other[1], mesa::GRAPHICS.dwords[3..]);
        let idx = mesa::COMPUTE.indexed[0];
        assert_eq!(
            other[2],
            vec![
                Pm4Builder::type3_header(PACKET3_SET_SH_REG_INDEX, 2),
                field_set(
                    (idx.offset - f::SI_SH_REG_OFFSET) / 4,
                    f::PFP_SET_SH_REG_INDEX_INDEX.1,
                    idx.index
                ),
                idx.value,
            ]
        );
    }

    /// Shadowing as radeonsi's gfx12 user queues set it, bits worked from
    /// AMD's packet table: loads of context, compute and graphics sh and
    /// uconfig registers (bits 1, 24, 16, 15) with the update bit (31), and
    /// shadowing of the same plus global config (bit 0).
    #[test]
    fn the_preamble_starts_by_shadowing_every_register_class() {
        let words = build(&Env {
            gc: navi48().gc,
            rings_va: mesa::RING_VA,
            borders_va: 0,
        })
        .unwrap();
        assert_eq!(words[..3], [0xc001_2800, 0x8101_8002, 0x8101_8003]);
    }

    /// The border colour table's address in 256-byte units, its low 32
    /// bits and what is above them (`ac_cmdbuf.c`).
    #[test]
    fn the_preamble_points_the_card_at_the_border_colours() {
        let borders_va = 0x8012_3456_7800;
        let graphics = build(&Env {
            gc: navi48().gc,
            rings_va: mesa::RING_VA,
            borders_va,
        });
        let (draw, dispatch) = ((0x28080, 0x28084), (0x30e00, 0x30e04));
        for (words, pairs) in [
            (graphics, &[draw, dispatch][..]),
            (build_compute(borders_va), &[dispatch]),
        ] {
            let (regs, _) = decode(&words.unwrap());
            for (lo, hi) in pairs {
                assert_eq!(regs.get(lo), Some(&0x1234_5678));
                assert_eq!(regs.get(hi), Some(&0x80));
            }
        }
    }

    /// For 4 shader engines, by mesa's rule worked by hand: 1400 KiB per
    /// engine rounds up to 22 * 64 KiB; 16384 positions of 16 bytes are
    /// 256 KiB and 16368 primitives of 4 bytes 65472 bytes per share; the
    /// position ring starts after 4 attribute shares, its 16 shares take 4
    /// MiB, and the primitive ring's 16 shares round up to 1 MiB.
    #[test]
    fn rings_are_sized_by_mesas_rule() {
        let r = rings(&navi48().gc);
        assert_eq!(
            r,
            Rings {
                attribute_per_se: 1_441_792,
                pos_per_se: 262_144,
                prim_per_se: 65_472,
                pos_offset: 5_767_168,
                prim_offset: 9_961_472,
                bytes: 11_010_048,
            }
        );
    }
}
