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
use crate::{Layout, SimError, Space, field, pushed, run_group, unwritten, valu};

const POS0: u8 = 12;
const POS1: u8 = 13;
const PRIM: u8 = 20;
const GS_ALLOC_REQ: u16 = 9;
pub(crate) const LANES: usize = 32;
pub(crate) const MAX_STEPS: u64 = 1 << 20;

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
    pub size: Option<f32>,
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
    let prims = lanes_gs.iter().map(|&(p, invocation)| {
        let (first, rest) = p.verts.split_at(p.verts.len().min(3));
        [packed(first) | invocation << 27, p.id, packed(rest)]
    });
    let mut launch = Launch {
        rsrc: [r1, r2],
        user: &[],
        verts: &s.verts,
        prims: &prims.collect::<Vec<_>>(),
        room: [most_verts, most_prims],
        last_wave_first: s.last_wave_first,
    };
    let count = launch.waves();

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

    launch.user = &user[..user_sgprs(r2)];
    let mut program = program(Code::Words(&sh.code), r1)?;
    let waves = launch.run(&mut program, &mut l.mem)?;
    let corners = sh.gives.map_or(3, |prim| prim as usize);
    let made = collect(&waves, launch.room, sh.gives.is_some(), corners)?;

    let mut given = Given {
        verts: made.verts,
        prims: made.prims.into_iter().map(|(_, of)| of).collect(),
        undefined: waves.iter().filter_map(|w| w.undefined.get()).collect(),
        ..Given::default()
    };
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

pub(crate) fn packed(verts: &[u32]) -> u32 {
    (0..).zip(verts).fold(0, |x, (k, v)| x | v << (9 * k))
}

pub(crate) fn user_sgprs(r2: u32) -> usize {
    let msb = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR_MSB);
    (field(r2, d::SPI_SHADER_PGM_RSRC2_GS_USER_SGPR) | msb << 5) as usize
}

pub(crate) fn program(code: Code, r1: u32) -> Result<Program, SimError> {
    let mode = field(r1, d::SPI_SHADER_PGM_RSRC1_GS_FLOAT_MODE);
    Ok(Program::new(code, valu::Fp::from_float_mode(mode)?))
}

pub(crate) struct Launch<'a> {
    pub rsrc: [u32; 2],
    pub user: &'a [u32],
    pub verts: &'a [[u32; 2]],
    /// Each lane's packed corners, primitive id, and corners past the third.
    pub prims: &'a [[u32; 3]],
    /// The most vertices and primitives the subgroup may export.
    pub room: [usize; 2],
    pub last_wave_first: bool,
}

impl Launch<'_> {
    fn waves(&self) -> usize {
        let [verts, prims] = self.room;
        let lanes = verts.max(prims).max(self.verts.len()).max(self.prims.len());
        lanes.div_ceil(LANES).max(1)
    }

    fn wave(&self, w: usize) -> Wave {
        let [r1, r2] = self.rsrc;
        let vgprs = (field(r1, d::SPI_SHADER_PGM_RSRC1_GS_VGPRS) as usize + 1) * 8;
        let last_prim = field(r1, d::SPI_SHADER_PGM_RSRC1_GS_GS_VGPR_COMP_CNT) as usize;
        let last_vert = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_ES_VGPR_COMP_CNT) as usize;
        let scratch = field(r2, d::SPI_SHADER_PGM_RSRC2_GS_SCRATCH_EN) != 0;
        let mut wave = Wave::new(WaveSize::W32, vgprs, scratch);
        let here = |n: usize| n.saturating_sub(w * LANES).min(LANES) as u32;
        let own = here(self.verts.len()) | here(self.prims.len()) << 8;
        let [verts, prims] = self.room.map(|n| n as u32);
        wave.set_sgpr(2, verts << 12 | prims << 22);
        wave.set_sgpr(3, own | (w as u32) << 24 | (self.waves() as u32) << 28);
        wave.set_sgpr(5, 0);
        for (i, &u) in self.user.iter().enumerate() {
            wave.set_sgpr(8 + i as u8, u);
        }
        for lane in 0..LANES {
            let at = w * LANES + lane;
            let prim = self.prims.get(at).into_iter().flatten().take(last_prim + 1);
            let vert = self.verts.get(at).into_iter().flatten().take(last_vert + 1);
            for (r, &x) in (0..).zip(prim).chain((3..).zip(vert)) {
                wave.set_vgpr(r, lane, x);
            }
        }
        // As seen on the card, whatever the wave's counts.
        wave.set_exec(1, 1);
        wave
    }

    pub(crate) fn run(
        &self,
        program: &mut Program,
        mem: &mut dyn Space,
    ) -> Result<Vec<Wave>, SimError> {
        let mut waves: Vec<Wave> = (0..self.waves()).map(|w| self.wave(w)).collect();
        let lds = field(self.rsrc[1], d::SPI_SHADER_PGM_RSRC2_GS_LDS_SIZE) as usize * 512;
        let mut lds = unwritten(lds);
        let mut approximate = Vec::new();
        let mut env = Env::new(mem, &mut lds, &mut approximate);
        if self.last_wave_first {
            waves.reverse();
        }
        run_group(&mut waves, program, &mut env, MAX_STEPS)?;
        if self.last_wave_first {
            waves.reverse();
        }
        Ok(waves)
    }
}

pub(crate) struct Made {
    pub verts: Vec<Vertex>,
    pub prims: Vec<(usize, Vec<usize>)>,
}

/// What `waves` exported, in primitives of `corners`. A geometry shader
/// `asks` for the room it fills, and nothing else may.
pub(crate) fn collect(
    waves: &[Wave],
    [mut verts, mut prims]: [usize; 2],
    asks: bool,
    corners: usize,
) -> Result<Made, SimError> {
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
    if asks {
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
    let mut named: Vec<Option<u32>> = alloc::vec![None; prims];
    let mut done = alloc::vec![false; verts];
    let mut given = alloc::vec![Vertex::default(); verts];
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
            let slot = named.get_mut(at).ok_or_else(nowhere)?;
            if slot.replace(words[0]).is_some() {
                return Err(fault(format!("primitive {at} exported twice")));
            }
            continue;
        }
        let (v, done) = given
            .get_mut(at)
            .zip(done.get_mut(at))
            .ok_or_else(nowhere)?;
        match (target, enabled) {
            (POS0, 0xf) => v.position = words.map(f32::from_bits),
            (POS1, 0b001 | 0b100 | 0b101) => {
                v.size = (enabled & 1 != 0).then(|| f32::from_bits(words[0]));
                v.layer = (enabled & 4 != 0).then_some(words[2]);
            }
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
    if done.contains(&false) || named.contains(&None) {
        return Err(fault(
            "a vertex or a primitive there is room for never comes",
        ));
    }
    let mut out = Vec::new();
    for (lane, p) in named.into_iter().flatten().enumerate() {
        if p >> 31 != 0 {
            continue;
        }
        let of: Vec<usize> = (0..corners)
            .map(|k| (p >> (9 * k) & 0xff) as usize)
            .collect();
        if of.iter().any(|&v| v >= verts) {
            return Err(fault(format!("primitive {p:#x} names no vertex given")));
        }
        out.push((lane, of));
    }
    Ok(Made {
        verts: given,
        prims: out,
    })
}
