//! Runs a draw as its packets and registers say: vertices through the ngg
//! program a wave at a time, then the pixels of what it makes in waves of
//! eight quads, and their exports into the targets, all in order.

use alloc::rc::Rc;
use alloc::vec::Vec;
use alloc::{format, vec};

use stel_compiler::WaveSize;
use stel_compiler::gfx12::rsrc_defs as d;
use stel_core::gc::v12_0_cb::TARGETS;
use stel_core::gc::{v12_0_cb_defs as e, v12_0_regs as r};
use stel_core::reg::Reg;

use crate::cp::Regs;
use crate::exec::{Attribute, Code, DUAL, Env, Flow, Program, Sent, Wave};
use crate::ngg::{self, LANES, Launch, MAX_STEPS, Vertex};
use crate::raster::{Corner, Pixel, Quad, Raster};
use crate::target::{Color, Deep, exported};
use crate::{SimError, Space, field, valu};

const QUADS: usize = LANES / 4;
const MRTZ: u8 = 8;
/// The bits of `SPI_PS_INPUT_ENA` that give barycentric weights.
const BARYCENTRICS: u32 = 0x7f;
/// `SPI_PS_INPUT_CNTL.OFFSET` of a parameter that no vertex exports.
const ABSENT: u32 = 0x20;

pub(crate) struct Draw {
    pub indices: Option<(u64, u32)>,
    pub count: u32,
    pub instances: u32,
}

/// Corners in winding order, and which of them flat attributes come from.
#[derive(Clone, Copy)]
struct Primitive {
    corners: [u32; 3],
    flat: usize,
    id: u32,
}

fn fault(what: &str) -> SimError {
    SimError::Fault(what.into())
}

fn unsupported(what: &str) -> SimError {
    SimError::Unsupported(what.into())
}

pub(crate) fn index_bytes(regs: &Regs) -> Result<u64, SimError> {
    match r::VGT_INDEX_TYPE_INDEX_TYPE.get(regs.get(r::VGT_INDEX_TYPE)) {
        e::VGT_INDEX_16 => Ok(2),
        e::VGT_INDEX_32 => Ok(4),
        e::VGT_INDEX_8 => Ok(1),
        t => Err(SimError::Unsupported(format!("index type {t}"))),
    }
}

fn registers(regs: &Regs, first: Reg, n: u32) -> Vec<u32> {
    (0..n).map(|k| regs.get(first.after(k))).collect()
}

/// `None` where the restart index cuts a strip.
fn vertices(regs: &Regs, draw: &Draw, mem: &dyn Space) -> Result<Vec<Option<u32>>, SimError> {
    let Some((va, most)) = draw.indices else {
        return Ok((0..draw.count).map(Some).collect());
    };
    let bytes = index_bytes(regs)? as usize;
    let on = r::GE_MULTI_PRIM_IB_RESET_EN_RESET_EN.get(regs.get(r::GE_MULTI_PRIM_IB_RESET_EN));
    let restart = (on != 0).then(|| regs.get(r::VGT_MULTI_PRIM_IB_RESET_INDX));
    let mut held = vec![0; draw.count.min(most) as usize * bytes];
    mem.read(va, &mut held)?;
    let word = |b: &[u8]| (b.iter().rev()).fold(0, |v, &b| v << 8 | u32::from(b));
    let read = held.chunks_exact(bytes).map(word);
    let all = read.chain(core::iter::repeat(0)).take(draw.count as usize);
    Ok(all.map(|i| (Some(i) != restart).then_some(i)).collect())
}

fn primitives(
    kind: u32,
    last: bool,
    vertices: &[Option<u32>],
) -> Result<(usize, Vec<Primitive>), SimError> {
    let (corners, list) = match kind {
        e::DI_PT_POINTLIST => (1, true),
        e::DI_PT_LINELIST => (2, true),
        e::DI_PT_LINESTRIP => (2, false),
        e::DI_PT_TRILIST => (3, true),
        e::DI_PT_TRIFAN | e::DI_PT_TRISTRIP => (3, false),
        k => return Err(SimError::Unsupported(format!("primitive type {k}"))),
    };
    let mut out = Vec::new();
    for run in vertices.split(Option::is_none) {
        let run: Vec<u32> = run.iter().flatten().copied().collect();
        if run.len() < corners {
            continue;
        }
        let step = if list { corners } else { 1 };
        for i in (0..=run.len() - corners).step_by(step) {
            let at = |k: usize| run.get(i + k).copied().unwrap_or(0);
            let end = corners - 1;
            let (corners, flat) = match kind {
                e::DI_PT_TRISTRIP if i % 2 == 1 && last => ([at(1), at(0), at(2)], 2),
                e::DI_PT_TRISTRIP if i % 2 == 1 => ([at(0), at(2), at(1)], 0),
                e::DI_PT_TRIFAN if last => ([run[0], at(1), at(2)], 2),
                e::DI_PT_TRIFAN => ([at(1), at(2), run[0]], 0),
                _ => ([at(0), at(1), at(2)], if last { end } else { 0 }),
            };
            let id = out.len() as u32;
            out.push(Primitive { corners, flat, id });
        }
    }
    Ok((corners, out))
}

struct Shading {
    code: u64,
    vgprs: usize,
    scratch: bool,
    user: Vec<u32>,
    enabled: u32,
    addressed: u32,
    params: Vec<u32>,
    fp: valu::Fp,
    formats: u32,
    places: Vec<u8>,
    exports_depth: bool,
    exports_mask: bool,
    tests_first: bool,
    always_runs: bool,
}

impl Shading {
    fn of(regs: &Regs) -> Result<Self, SimError> {
        let [r1, r2] = regs.run(r::SPI_SHADER_PGM_RSRC1_PS);
        let users = field(r2, d::SPI_SHADER_PGM_RSRC2_PS_USER_SGPR)
            | field(r2, d::SPI_SHADER_PGM_RSRC2_PS_USER_SGPR_MSB) << 5;
        let out = regs.get(r::SPI_SHADER_GS_OUT_CONFIG_PS);
        let params = r::SPI_SHADER_GS_OUT_CONFIG_PS_NUM_INTERP.get(out);
        let control = regs.get(r::DB_SHADER_CONTROL);
        let mask = regs.get(r::CB_SHADER_MASK);
        if r::DB_ALPHA_TO_MASK_ALPHA_TO_MASK_ENABLE.get(regs.get(r::DB_ALPHA_TO_MASK)) != 0 {
            return Err(unsupported("alpha to coverage"));
        }
        let enabled = regs.get(r::SPI_PS_INPUT_ENA);
        let addressed = regs.get(r::SPI_PS_INPUT_ADDR);
        if enabled & BARYCENTRICS == 0 {
            return Err(fault(
                "a pixel shader given no barycentric set, which hangs the card",
            ));
        }
        if enabled & !addressed != 0 {
            return Err(fault("a pixel shader's input enabled with no address"));
        }
        let exports_depth = r::DB_SHADER_CONTROL_Z_EXPORT_ENABLE.get(control) != 0;
        let exports_mask = r::DB_SHADER_CONTROL_MASK_EXPORT_ENABLE.get(control) != 0;
        let kills = r::DB_SHADER_CONTROL_KILL_ENABLE.get(control) != 0;
        let early = r::DB_SHADER_CONTROL_DEPTH_BEFORE_SHADER.get(control) != 0;
        Ok(Self {
            code: regs.program_va(r::SPI_SHADER_PGM_LO_PS, r::SPI_SHADER_PGM_LO_PS.after(1)),
            vgprs: (field(r1, d::SPI_SHADER_PGM_RSRC1_PS_VGPRS) as usize + 1) * 8,
            scratch: field(r2, d::SPI_SHADER_PGM_RSRC2_PS_SCRATCH_EN) != 0,
            user: registers(regs, r::SPI_SHADER_USER_DATA_PS_0, users),
            enabled,
            addressed,
            params: registers(regs, r::SPI_PS_INPUT_CNTL_0, params),
            fp: valu::Fp::from_float_mode(field(r1, d::SPI_SHADER_PGM_RSRC1_PS_FLOAT_MODE))?,
            formats: regs.get(r::SPI_SHADER_COL_FORMAT),
            places: (0..TARGETS as u8)
                .filter(|&i| mask >> (4 * i) & 0xf != 0)
                .collect(),
            exports_depth,
            exports_mask,
            tests_first: early || !(exports_depth || exports_mask || kills),
            always_runs: r::DB_SHADER_CONTROL_EXEC_ON_NOOP.get(control) != 0,
        })
    }

    fn attributes(&self, prim: &Shown) -> Rc<[Attribute]> {
        let whole = |v: [u32; 4]| v.map(|v| [f32::from_bits(v), 0.0, 0.0]);
        let one = |cntl: &u32| -> Attribute {
            if r::SPI_PS_INPUT_CNTL_0_PT_SPRITE_TEX.get(*cntl) != 0 {
                return [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3], [1.0, 0.0, 0.0]];
            }
            let slot = r::SPI_PS_INPUT_CNTL_0_OFFSET.get(*cntl);
            if slot & ABSENT != 0 {
                let [xyz, w] = match r::SPI_PS_INPUT_CNTL_0_DEFAULT_VAL.get(*cntl) {
                    0 => [0.0, 0.0],
                    1 => [0.0, 1.0],
                    2 => [1.0, 0.0],
                    _ => [1.0, 1.0],
                };
                return whole([xyz, xyz, xyz, w].map(f32::to_bits));
            }
            let slot = slot as usize;
            if r::SPI_PS_INPUT_CNTL_0_PRIM_ATTR.get(*cntl) != 0 {
                return whole(prim.own.get(slot).copied().unwrap_or_default());
            }
            let of = |k: usize| prim.params.get(k).and_then(|p| p.get(slot).copied());
            if r::SPI_PS_INPUT_CNTL_0_FLAT_SHADE.get(*cntl) != 0 {
                return whole(of(prim.flat).unwrap_or_default());
            }
            let first = of(0).unwrap_or_default().map(f32::from_bits);
            let past = |k: usize, c: usize| of(k).map_or(0.0, |v| f32::from_bits(v[c]) - first[c]);
            core::array::from_fn(|c| [first[c], past(1, c), past(2, c)])
        };
        self.params.iter().map(one).collect()
    }

    fn launch(&self, quads: &[Shaded]) -> (Wave, u64) {
        let mut wave = Wave::new(WaveSize::W32, self.vgprs, self.scratch);
        for (k, &u) in self.user.iter().enumerate() {
            wave.set_sgpr(k as u8, u);
        }
        // The mask of quads that begin a primitive, which each quad here knows
        // by itself.
        wave.set_sgpr(self.user.len() as u8, 0);
        let mut live = 0u64;
        for (q, shaded) in quads.iter().enumerate() {
            live |= u64::from(shaded.quad.covers) << (4 * q);
            for (l, p) in shaded.quad.pixels.iter().enumerate() {
                let lane = 4 * q + l;
                for (k, v) in self.given(shaded, l, p).into_iter().enumerate() {
                    if let Some(v) = v {
                        wave.set_vgpr(k, lane, v);
                    }
                }
            }
            wave.quads.push(Rc::clone(&shaded.attributes));
        }
        wave.set_exec(1, live);
        (wave, live)
    }

    fn given(&self, of: &Shaded, l: usize, p: &Pixel) -> Vec<Option<u32>> {
        let [x, y] = of.quad.place(l);
        let covered = of.quad.covers >> l & 1;
        let persp = p.persp.map(f32::to_bits);
        let linear = p.linear.map(f32::to_bits);
        let over = [p.persp[0] / p.w, p.persp[1] / p.w, 1.0 / p.w].map(f32::to_bits);
        let mid = |v: u32| [(v as f32 + 0.5).to_bits()];
        let all: [&[u32]; 16] = [
            &persp,
            &persp,
            &persp,
            &over,
            &linear,
            &linear,
            &linear,
            &[0],
            &mid(x),
            &mid(y),
            &[p.z.to_bits()],
            &[p.w.to_bits()],
            &[if of.back { 0 } else { u32::MAX }],
            &[of.layer << 16],
            &[covered],
            &[x | y << 16],
        ];
        let has = |of: u32, k: usize| of >> k & 1 != 0;
        let placed = all
            .iter()
            .enumerate()
            .filter(|&(k, _)| has(self.addressed, k));
        placed
            .flat_map(|(k, v)| v.iter().map(move |&v| has(self.enabled, k).then_some(v)))
            .collect()
    }
}

struct Shown {
    corners: Vec<Corner>,
    params: Vec<Vec<[u32; 4]>>,
    own: Vec<[u32; 4]>,
    flat: usize,
    layer: u32,
}

struct Shaded {
    quad: Quad,
    attributes: Rc<[Attribute]>,
    back: bool,
    layer: u32,
}

struct Bound {
    layer: u32,
    colors: Vec<Option<Color>>,
    deep: Deep,
}

struct Pipe<'a> {
    regs: &'a Regs,
    raster: Raster,
    shading: Shading,
    bound: Option<Bound>,
    programs: Vec<(u64, Program<'a>)>,
    waiting: Vec<Shaded>,
    counts: bool,
    passed: u64,
}

impl Pipe<'_> {
    fn bind(&mut self, layer: u32) -> Result<&Bound, SimError> {
        let bound = match self.bound.take() {
            Some(bound) if bound.layer == layer => bound,
            _ => {
                let colors = (0..TARGETS as u8).map(|i| Color::of(self.regs, i, layer));
                Bound {
                    layer,
                    colors: colors.collect::<Result<_, _>>()?,
                    deep: Deep::of(self.regs, layer)?,
                }
            }
        };
        Ok(self.bound.insert(bound))
    }

    fn show(&mut self, prim: &Shown, mem: &mut dyn Space) -> Result<(), SimError> {
        let covered = self.raster.covered(&prim.corners);
        if covered.quads.is_empty() {
            return Ok(());
        }
        let attributes = self.shading.attributes(prim);
        for quad in covered.quads {
            self.waiting.push(Shaded {
                quad,
                attributes: Rc::clone(&attributes),
                back: covered.back,
                layer: prim.layer,
            });
            if self.waiting.len() == QUADS {
                self.shade(mem)?;
            }
        }
        Ok(())
    }

    fn test(
        &mut self,
        of: &Shaded,
        at: [u32; 2],
        z: f32,
        mem: &mut dyn Space,
    ) -> Result<bool, SimError> {
        let passes = self.bind(of.layer)?.deep.test(at, z, of.back, mem)?;
        self.passed += u64::from(passes && self.counts);
        Ok(passes)
    }

    fn shade(&mut self, mem: &mut dyn Space) -> Result<(), SimError> {
        let mut quads = core::mem::take(&mut self.waiting);
        if self.shading.tests_first {
            for q in &mut quads {
                let mut covers = 0;
                for l in (0..4).filter(|l| q.quad.covers >> l & 1 != 0) {
                    let (at, z) = (q.quad.place(l), q.quad.pixels[l].z);
                    let passes = self.test(q, at, z, mem)?;
                    covers |= u32::from(passes) << l;
                }
                q.quad.covers = covers;
            }
        }
        if !self.shading.always_runs {
            quads.retain(|q| q.quad.covers != 0);
        }
        if quads.is_empty() {
            return Ok(());
        }
        let (mut wave, live) = self.shading.launch(&quads);
        self.run(&mut wave, mem)?;
        self.merge(&quads, &wave, live, mem)
    }

    fn run(&mut self, wave: &mut Wave, mem: &mut dyn Space) -> Result<(), SimError> {
        let (mut lds, mut approximate) = (Vec::new(), Vec::new());
        let mut env = Env::new(mem, &mut lds, &mut approximate);
        let mut at = self.shading.code;
        loop {
            let known = self.programs.iter().position(|p| p.0 == at);
            let known = known.unwrap_or_else(|| {
                let program = Program::new(Code::At(at), self.shading.fp);
                self.programs.push((at, program));
                self.programs.len() - 1
            });
            match crate::run_wave(wave, &mut self.programs[known].1, &mut env, MAX_STEPS)? {
                Flow::End => return Ok(()),
                Flow::Jump(va) => {
                    wave.restart();
                    at = va;
                }
                _ => return Err(unsupported("a barrier among pixels")),
            }
        }
    }

    fn merge(
        &mut self,
        quads: &[Shaded],
        wave: &Wave,
        live: u64,
        mem: &mut dyn Space,
    ) -> Result<(), SimError> {
        let mut words = vec![[None::<[u32; 4]>; TARGETS + 1]; LANES];
        let mut dual = [[None::<[u32; 4]>; 2]; LANES];
        let mut done = 0u64;
        for s in &wave.sent {
            let &Sent::Export {
                lane,
                target,
                done: last,
                enabled,
                words: w,
            } = s
            else {
                continue;
            };
            done |= u64::from(last) << lane;
            if enabled == 0 {
                continue;
            }
            match target {
                t if t < MRTZ => words[lane][usize::from(t)] = Some(w),
                MRTZ => words[lane][TARGETS] = Some(w),
                t if t == DUAL[0] => dual[lane][0] = Some(w),
                t if t == DUAL[1] => dual[lane][1] = Some(w),
                t => return Err(SimError::Unsupported(format!("export {t} of a pixel"))),
            }
        }
        for lane in (0..4 * quads.len()).filter(|l| live & done & 1 << l != 0) {
            let (q, l) = (&quads[lane / 4], lane % 4);
            let at = q.quad.place(l);
            let said = words[lane][TARGETS];
            if self.shading.exports_mask && said.is_some_and(|w| w[2] & 1 == 0) {
                continue;
            }
            if !self.shading.tests_first {
                let own = said.filter(|_| self.shading.exports_depth);
                let z = own.map_or(q.quad.pixels[l].z, |w| f32::from_bits(w[0]).clamp(0.0, 1.0));
                if !self.test(q, at, z, mem)? {
                    continue;
                }
            }
            let format = |place: usize| self.shading.formats >> (4 * place) & 0xf;
            let mut given = Vec::new();
            // The first lane of a pair has the first source of both lanes, and
            // the second the second.
            let (even, which) = (lane & !1, lane & 1);
            if let (Some(a), Some(b)) = (dual[even][which], dual[even + 1][which]) {
                let [a, b] = [a, b].map(|w| exported(format(0), w));
                given.push((0, [a?, b?]));
            }
            for (place, &i) in self.shading.places.iter().enumerate() {
                if let Some(w) = words[lane][place] {
                    given.push((usize::from(i), [exported(format(place), w)?, [0; 4]]));
                }
            }
            for (i, [src, other]) in given {
                if let Some(target) = &self.bind(q.layer)?.colors[i] {
                    target.write(at, src, other, mem)?;
                }
            }
        }
        Ok(())
    }
}

struct Vertices<'a> {
    program: Program<'a>,
    rsrc: [u32; 2],
    user: Vec<u32>,
    ring: u64,
    params: usize,
    own: usize,
}

impl Vertices<'_> {
    fn of(regs: &Regs) -> Result<Self, SimError> {
        let stages = regs.get(r::VGT_SHADER_STAGES_EN);
        if r::VGT_SHADER_STAGES_EN_GS_EN.get(stages) != 0 {
            return Err(unsupported("a geometry shader's draw"));
        }
        let rsrc: [u32; 2] = regs.run(r::SPI_SHADER_PGM_RSRC1_GS);
        let users = ngg::user_sgprs(rsrc[1]) as u32;
        let out = regs.get(r::SPI_SHADER_GS_OUT_CONFIG_PS);
        let none = r::SPI_SHADER_GS_OUT_CONFIG_PS_NO_PC_EXPORT.get(out) != 0;
        let params = r::SPI_SHADER_GS_OUT_CONFIG_PS_VS_EXPORT_COUNT.get(out) as usize + 1;
        let code = regs.program_va(r::SPI_SHADER_PGM_LO_ES, r::SPI_SHADER_PGM_HI_ES);
        Ok(Self {
            program: ngg::program(Code::At(code), rsrc[0])?,
            rsrc,
            user: registers(regs, r::SPI_SHADER_USER_DATA_GS_0, users),
            ring: u64::from(regs.get(r::SPI_ATTRIBUTE_RING_BASE)) << 16,
            params: if none { 0 } else { params },
            own: r::SPI_SHADER_GS_OUT_CONFIG_PS_PRIM_EXPORT_COUNT.get(out) as usize,
        })
    }

    /// The ring holds each attribute slot of 32 lanes together.
    fn ring(
        &self,
        lane: usize,
        first: usize,
        n: usize,
        mem: &dyn Space,
    ) -> Result<Vec<[u32; 4]>, SimError> {
        let one = |slot: usize| {
            let mut b = [0u8; 16];
            mem.read(self.ring + 16 * (slot * LANES + lane) as u64, &mut b)?;
            let words = b.as_chunks::<4>().0;
            Ok(core::array::from_fn(|k| u32::from_le_bytes(words[k])))
        };
        (first..first + n).map(one).collect()
    }

    fn run(
        &mut self,
        verts: &[u32],
        instance: u32,
        prims: &[(Primitive, [u32; 3])],
        corners: usize,
        mem: &mut dyn Space,
    ) -> Result<Vec<Shown>, SimError> {
        let verts: Vec<[u32; 2]> = verts.iter().map(|&v| [v, instance]).collect();
        let lanes: Vec<[u32; 3]> = prims
            .iter()
            .map(|(prim, at)| [ngg::packed(&at[..corners]), prim.id, 0])
            .collect();
        let launch = Launch {
            rsrc: self.rsrc,
            user: &self.user,
            verts: &verts,
            prims: &lanes,
            room: [verts.len(), prims.len()],
            last_wave_first: false,
        };
        let waves = launch.run(&mut self.program, mem)?;
        let made = ngg::collect(&waves, launch.room, false, corners)?;
        let shown = |(lane, of): (usize, Vec<usize>)| {
            let params = of.iter().map(|&v| self.ring(v, 0, self.params, mem));
            let mut own = vec![[0; 4]; self.params];
            own.extend(self.ring(lane, self.params, self.own, mem)?);
            Ok(Shown {
                corners: of.iter().map(|&v| corner(&made.verts[v])).collect(),
                params: params.collect::<Result<_, _>>()?,
                own,
                flat: prims[lane].0.flat,
                layer: made.verts[of[0]].layer.unwrap_or(0),
            })
        };
        made.prims.into_iter().map(shown).collect()
    }
}

fn corner(v: &Vertex) -> Corner {
    Corner {
        at: v.position,
        size: v.size,
    }
}

fn counts(regs: &Regs) -> Result<bool, SimError> {
    let control = regs.get(r::DB_COUNT_CONTROL);
    if r::DB_COUNT_CONTROL_ZPASS_ENABLE.get(control) == 0 {
        return Ok(false);
    }
    let whole = [
        r::DB_COUNT_CONTROL_PERFECT_ZPASS_COUNTS,
        r::DB_COUNT_CONTROL_DISABLE_CONSERVATIVE_ZPASS_COUNTS,
        r::DB_COUNT_CONTROL_SLICE_EVEN_ENABLE,
        r::DB_COUNT_CONTROL_SLICE_ODD_ENABLE,
    ];
    match whole.iter().all(|f| f.get(control) != 0) {
        true => Ok(true),
        false => Err(unsupported("a count of some of the pixels")),
    }
}

/// The number of pixels that passed the tests, if they are counted.
pub(crate) fn run(regs: &Regs, draw: &Draw, mem: &mut dyn Space) -> Result<u64, SimError> {
    let kind = r::VGT_PRIMITIVE_TYPE_PRIM_TYPE.get(regs.get(r::VGT_PRIMITIVE_TYPE));
    let mode = regs.get(r::PA_SU_SC_MODE_CNTL);
    let last = r::PA_SU_SC_MODE_CNTL_PROVOKING_VTX_LAST.get(mode) != 0;
    let (corners, prims) = primitives(kind, last, &vertices(regs, draw, mem)?)?;
    let mut vs = Vertices::of(regs)?;
    let raster = Raster::of(regs)?;
    let shows = raster.rasterizes();
    let mut pipe = Pipe {
        regs,
        raster,
        shading: Shading::of(regs)?,
        bound: None,
        programs: Vec::new(),
        waiting: Vec::new(),
        counts: counts(regs)?,
        passed: 0,
    };
    for instance in 0..draw.instances {
        let mut rest = &prims[..];
        while !rest.is_empty() {
            let mut verts: Vec<u32> = Vec::new();
            let mut batch = Vec::new();
            for p in rest.iter().take(LANES) {
                let new = p.corners[..corners].iter().filter(|v| !verts.contains(v));
                if verts.len() + new.count() > LANES {
                    break;
                }
                let mut at = [0; 3];
                for (k, v) in p.corners[..corners].iter().enumerate() {
                    at[k] = verts.iter().position(|o| o == v).unwrap_or_else(|| {
                        verts.push(*v);
                        verts.len() - 1
                    }) as u32;
                }
                batch.push((*p, at));
            }
            rest = &rest[batch.len()..];
            for shown in vs.run(&verts, instance, &batch, corners, mem)? {
                if shows {
                    pipe.show(&shown, mem)?;
                }
            }
        }
    }
    pipe.shade(mem)?;
    Ok(pipe.passed)
}
