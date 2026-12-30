//! One subgroup of an ngg program, launched as the card launches it, and what
//! it hands the rasterizer. A subgroup that exports other than what it asked
//! for hangs the card, so here that is a fault.

use alloc::format;
use alloc::vec::Vec;

use stel_compiler::gfx12::rsrc_defs as d;
use stel_compiler::{VertexShader, WaveSize};
use stel_core::gc::v12_0_rsrc::{raw_buffer, vertex_buffer};
use stel_core::gc::v12_0_rsrc_defs::GFX11_FORMAT_32_32_32_32_FLOAT;

use crate::exec::{Code, Env, Program, Sent, Wave};
use crate::{Layout, SimError, field, pushed, run_group, unwritten, valu};

const POS0: u8 = 12;
const PRIM: u8 = 20;
const GS_ALLOC_REQ: u16 = 9;
const LANES: usize = 32;

#[derive(Clone, Debug)]
pub struct Primitive {
    pub verts: Vec<u32>,
    pub id: u32,
}

pub const FETCHED_VA: u64 = 1 << 40;

#[derive(Clone, Debug, Default)]
pub struct Subgroup {
    /// Each one's index and instance.
    pub verts: Vec<[u32; 2]>,
    pub prims: Vec<Primitive>,
    pub push: Vec<u32>,
    /// The base vertex, the base instance and the draw's index.
    pub draw: [u32; 3],
    pub view: u32,
    /// The one to run, where each has a subgroup of its own.
    pub invocation: u32,
    pub xfb: Vec<Vec<u8>>,
    /// What lies at `FETCHED_VA`.
    pub fetched: Vec<u8>,
    pub vertex_table: Vec<u32>,
    pub last_wave_first: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vertex {
    pub position: [f32; 4],
    pub layer: Option<u32>,
    pub params: Vec<[u32; 4]>,
}

#[derive(Debug, Default)]
pub struct Given {
    pub verts: Vec<Vertex>,
    pub prims: Vec<Vec<usize>>,
    pub prim_params: Vec<[u32; 4]>,
    pub xfb: Vec<Vec<u8>>,
    pub counts: [u32; 2],
    pub undefined: Vec<usize>,
}

impl Given {
    pub fn drawn(&self) -> Vec<Vec<Vertex>> {
        let of = |p: &Vec<usize>| p.iter().map(|&v| self.verts[v].clone()).collect();
        self.prims.iter().map(of).collect()
    }
}

fn fault(what: impl Into<alloc::string::String>) -> SimError {
    SimError::Fault(what.into())
}

pub fn run_subgroup(sh: &VertexShader, s: &Subgroup) -> Result<Given, SimError> {
    let [r1, r2, _] = sh.rsrc;
    let mut l = Layout::new();
    let fill = &sh.subgroup;
    let each = match fill.apart {
        true => s.invocation..s.invocation + 1,
        false => 0..fill.invocations,
    };
    let lanes_gs: Vec<(&Primitive, u32)> = (s.prims.iter())
        .flat_map(|p| each.clone().map(move |i| (p, i)))
        .collect();
    let [most_verts, most_prims] = match sh.gives {
        Some(_) => [lanes_gs.len() * fill.max_verts as usize; 2],
        None => [s.verts.len(), s.prims.len()],
    };
    let filled = [s.verts.len(), s.prims.len(), most_verts];
    let most = [fill.verts_in, fill.prims_in, fill.verts_out];
    if filled.iter().zip(most).any(|(&n, most)| n > most as usize) {
        return Err(fault("a subgroup past what the program was built for"));
    }
    let lanes = [s.verts.len(), lanes_gs.len(), most_verts, most_prims];
    let count = lanes.into_iter().max().unwrap_or(0).div_ceil(LANES).max(1);

    let slots = sh.outputs.len() + usize::from(sh.prim_param.is_some());
    let stride = 16 * slots.max(1);
    let ring = l.map(alloc::vec![0; stride * count * LANES]);
    let captured: Vec<u64> = s.xfb.iter().map(|b| l.map(b.clone())).collect();
    let state = l.map(alloc::vec![0; 64]);

    let mut user = [0u32; 32];
    let mut put = |at: Option<u8>, words: &[u32]| {
        if let Some(at) = at.map(usize::from) {
            user[at..at + words.len()].copy_from_slice(words);
        }
    };
    let ud = &sh.user_data;
    if ud.sets.iter().any(Option::is_some) {
        return Err(SimError::Unsupported("a set".into()));
    }
    let records = (count * LANES) as u32;
    let format = GFX11_FORMAT_32_32_32_32_FLOAT;
    let desc = vertex_buffer(ring, records, stride as u32, format, [0, 1, 2, 3]);
    put(ud.attr_ring, &desc);
    put(Some(ud.base_vertex), &[s.draw[0]]);
    put(ud.base_instance, &[s.draw[1]]);
    put(ud.draw_index, &[s.draw[2]]);
    put(ud.view_index, &[s.view]);
    if let Some((at, words)) = pushed(ud.push, &s.push, &mut l) {
        put(Some(at), &words);
    }
    if ud.vertex_table.is_some() {
        l.mem.regions.push((FETCHED_VA, s.fetched.clone()));
        let table = s.vertex_table.iter().flat_map(|w| w.to_le_bytes());
        let va = l.map(table.collect());
        put(ud.vertex_table, &[va as u32, (va >> 32) as u32]);
    }
    if ud.xfb.is_some() {
        let mut table: Vec<u32> = Vec::new();
        for b in 0..stel_compiler::XFB_BUFFERS {
            let at = captured.get(b).zip(s.xfb.get(b));
            let desc = at.map_or(raw_buffer(0, 0), |(&va, b)| raw_buffer(va, b.len() as u32));
            table.extend(desc);
        }
        let verts = match sh.gives {
            Some(prim) => prim as u32,
            None => s.prims.first().map_or(0, |p| p.verts.len() as u32),
        };
        table.extend([state as u32, (state >> 32) as u32, verts, 0]);
        let va = l.map(table.iter().flat_map(|w| w.to_le_bytes()).collect());
        put(ud.xfb, &[va as u32, (va >> 32) as u32]);
    }

    let vgprs = (field(r1, d::SPI_SHADER_PGM_RSRC1_GS_VGPRS) as usize + 1) * 8;
    let last_prim = field(r1, d::SPI_SHADER_PGM_RSRC1_GS_GS_VGPR_COMP_CNT) as usize;
    let last_vert = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_ES_VGPR_COMP_CNT) as usize;
    let users = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR)
        | field(r2, d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR_MSB) << 5;
    let scratch = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_SCRATCH_EN) != 0;
    let mut waves: Vec<Wave> = Vec::new();
    for w in 0..count {
        let mut wave = Wave::new(WaveSize::W32, vgprs, scratch);
        let here = |n: usize| n.saturating_sub(w * LANES).min(LANES) as u32;
        let own = here(s.verts.len()) | here(lanes_gs.len()) << 8;
        let group = (most_verts as u32) << 12 | (most_prims as u32) << 22;
        wave.set_sgpr(2, group);
        wave.set_sgpr(3, own | (w as u32) << 24 | (count as u32) << 28);
        wave.set_sgpr(5, 0);
        for (i, &u) in user.iter().enumerate().take(users as usize) {
            wave.set_sgpr(8 + i as u8, u);
        }
        for lane in 0..LANES {
            let at = w * LANES + lane;
            if let Some(&(p, invocation)) = lanes_gs.get(at) {
                let packed = |verts: &[u32]| (0..).zip(verts).fold(0, |x, (k, v)| x | v << (9 * k));
                let (first, rest) = p.verts.split_at(p.verts.len().min(3));
                let regs = [packed(first) | invocation << 27, p.id, packed(rest)];
                for (r, &x) in regs.iter().enumerate().take(last_prim + 1) {
                    wave.set_vgpr(r, lane, x);
                }
            }
            if let Some(vert) = s.verts.get(at) {
                for (r, &x) in vert.iter().enumerate().take(last_vert + 1) {
                    wave.set_vgpr(3 + r, lane, x);
                }
            }
        }
        // As seen on the card, whatever the wave's counts.
        wave.set_exec(1, 1);
        waves.push(wave);
    }
    if s.last_wave_first {
        waves.reverse();
    }

    let lds = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_LDS_SIZE) as usize * 512;
    let mut lds = unwritten(lds);
    let fp = valu::Fp::from_float_mode(field(r1, d::SPI_SHADER_PGM_RSRC1_GS_FLOAT_MODE))?;
    let mut prog = Program::new(Code::Words(&sh.code), fp);
    let mut approximate = Vec::new();
    let mut env = Env::new(&mut l.mem, &mut lds, &mut approximate);
    run_group(&mut waves, &mut prog, &mut env, 1 << 20)?;
    if s.last_wave_first {
        waves.reverse();
    }

    let mut given = Given::default();
    given
        .undefined
        .extend(waves.iter().filter_map(|w| w.undefined.get()));
    collect(sh, &waves, [most_verts, most_prims], &mut given)?;
    let mem = &l.mem.regions;
    let word = |at: usize| {
        let b = &mem[0].1[at..at + 4];
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    };
    let param = |lane: usize, slot: usize| {
        core::array::from_fn(|c| word(stride * lane + 16 * slot + 4 * c))
    };
    let by_vertex = match (sh.gives, sh.prim_param) {
        (None, Some(slot)) => {
            given.prim_params = (0..most_prims).map(|p| param(p, slot.into())).collect();
            sh.outputs.len()
        }
        _ => slots,
    };
    for (lane, v) in given.verts.iter_mut().enumerate() {
        v.params = (0..by_vertex).map(|slot| param(lane, slot)).collect();
    }
    given.xfb = mem[1..=captured.len()]
        .iter()
        .map(|r| r.1.clone())
        .collect();
    let counts = mem[1 + captured.len()].1[48..].as_chunks().0;
    given.counts = [0, 1].map(|k| u32::from_le_bytes(counts[k]));
    Ok(given)
}

fn collect(
    sh: &VertexShader,
    waves: &[Wave],
    [mut verts, mut prims]: [usize; 2],
    given: &mut Given,
) -> Result<(), SimError> {
    let sent = || {
        waves
            .iter()
            .enumerate()
            .flat_map(|(w, x)| x.sent.iter().map(move |s| (w, s)))
    };
    let mut asked = sent().filter_map(|(w, s)| match *s {
        Sent::Message { which, m0 } => Some(((w, which), m0)),
        Sent::Export { .. } => None,
    });
    if sh.gives.is_some() {
        let (Some(((0, GS_ALLOC_REQ), m0)), None) = (asked.next(), asked.next()) else {
            return Err(fault("a subgroup asks for room once, by its first wave"));
        };
        let [v, p] = [m0 & 0x7ff, m0 >> 12 & 0x7ff].map(|n| n as usize);
        if v > verts || p > prims || (v == 0) != (p == 0) {
            return Err(fault(format!(
                "room asked for {v} vertices, {p} primitives"
            )));
        }
        [verts, prims] = [v, p];
    } else if asked.next().is_some() {
        return Err(fault("a passthrough subgroup asks for room"));
    }
    let mut packed: Vec<Option<u32>> = alloc::vec![None; prims];
    let mut done = alloc::vec![false; verts];
    given.verts = alloc::vec![Vertex::default(); verts];
    for (w, s) in sent() {
        let Sent::Export {
            lane,
            target,
            enabled,
            done: last,
            words,
        } = *s
        else {
            continue;
        };
        let at = w * LANES + lane;
        let nowhere = || fault(format!("export {target} by lane {at}, which has no room"));
        if target == PRIM {
            let slot = packed.get_mut(at).ok_or_else(nowhere)?;
            if slot.replace(words[0]).is_some() {
                return Err(fault(format!("primitive {at} exported twice")));
            }
            continue;
        }
        let (v, done) = given
            .verts
            .get_mut(at)
            .zip(done.get_mut(at))
            .ok_or_else(nowhere)?;
        match (target, enabled) {
            (POS0, 0xf) => v.position = words.map(f32::from_bits),
            (13, 0b100) => v.layer = Some(words[2]),
            _ => {
                return Err(SimError::Unsupported(format!(
                    "export {target}, {enabled:#x}"
                )));
            }
        }
        if core::mem::replace(done, last) {
            return Err(fault(format!("vertex {at} exports past its last")));
        }
    }
    if done.contains(&false) || packed.contains(&None) {
        return Err(fault(
            "a vertex or a primitive there is room for never comes",
        ));
    }
    let corners = sh.gives.map(|prim| prim as u32);
    for p in packed.into_iter().flatten().filter(|p| p >> 31 == 0) {
        let of: Vec<usize> = (0..corners.unwrap_or(3))
            .map(|k| (p >> (9 * k) & 0xff) as usize)
            .collect();
        if of.iter().any(|&v| v >= verts) {
            return Err(fault(format!("primitive {p:#x} names no vertex given")));
        }
        given.prims.push(of);
    }
    Ok(())
}
