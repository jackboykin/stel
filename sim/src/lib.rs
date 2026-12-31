//! `stel-sim`: run a compiled gfx12 compute shader's machine code on the cpu.

#![no_std]

extern crate alloc;
#[cfg(test)]
extern crate std;

mod bc;
pub mod cp;
mod draw;
mod exec;
mod image;
mod math;
pub mod ngg;
mod raster;
mod target;
mod valu;

use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};

pub use exec::{Code, Space};
use exec::{Env, Flow, Memory, Program, Wave};
pub use stel_compiler::WaveSize;
use stel_compiler::gfx12::rsrc_defs as d;
use stel_compiler::{ComputeShader, MAX_PUSH_CONSTANT_BYTES, PushLoc};
use stel_core::gc::v12_0_rsrc::{self as rsrc, ImageView, Sampler, raw_buffer};

#[derive(Clone, Debug)]
pub struct Buffer {
    pub set: u32,
    pub binding: u32,
    pub element: u32,
    pub data: Vec<u8>,
}

/// One image bound for the dispatch, at array element `element` of
/// `set.binding`: its descriptor is `view`'s with `va` where the simulator
/// places `texels`, and with a sampler the next slot holds the sampler's,
/// as a combined image sampler. `texels` is the view's level of every
/// layer of the image up to the view's last, row after row and layer after
/// layer, each texel the view format's size; the simulator lays them in
/// the surface as `view.tiling` has them, and hands them back in this
/// order.
#[derive(Clone, Debug)]
pub struct Image {
    pub set: u32,
    pub binding: u32,
    pub element: u32,
    pub view: ImageView,
    pub sampler: Option<Sampler>,
    pub texels: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Dispatch {
    pub groups: [u32; 3],
    pub buffers: Vec<Buffer>,
    pub images: Vec<Image>,
    pub push: Vec<u32>,
    pub max_steps: u64,
}

#[derive(Debug)]
pub struct Output {
    pub buffers: Vec<Vec<u8>>,
    pub images: Vec<Vec<u8>>,
    /// The approximate operations the dispatch executed (hardware is only
    /// specified to an ulp there), by name.
    pub approximate: Vec<&'static str>,
    /// Byte offsets of instructions that read a register no instruction
    /// had written, where hardware sees leftover contents and this
    /// simulator sees zero.
    pub undefined: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SimError {
    Decode(String),
    Unsupported(String),
    Fault(String),
    StepLimit(u64),
    Deadlock,
}

impl core::fmt::Display for SimError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SimError::Decode(m) => write!(f, "decode: {m}"),
            SimError::Unsupported(m) => write!(f, "unsupported: {m}"),
            SimError::Fault(m) => write!(f, "fault: {m}"),
            SimError::StepLimit(n) => write!(f, "a wave ran past {n} instructions"),
            SimError::Deadlock => write!(f, "barrier deadlock"),
        }
    }
}

impl core::error::Error for SimError {}

const SLOT: usize = stel_compiler::DESCRIPTOR_SLOT_BYTES as usize;
/// Each region starts on its own 64 KiB, so overrunning one faults rather
/// than reading the next.
const REGION_ALIGN: u64 = 1 << 16;
const BASE_VA: u64 = 0x10_0000_0000;
const TTMP7: u8 = 115;
const TTMP9: u8 = 117;
const MAX_WORKGROUP: u32 = 1024;

pub(crate) fn field(v: u32, f: (u32, u32)) -> u32 {
    (v & f.1) >> f.0
}

struct Layout {
    mem: Memory,
    next: u64,
}

impl Layout {
    fn new() -> Self {
        Layout {
            mem: Memory::default(),
            next: BASE_VA,
        }
    }

    fn reserve(&mut self, bytes: usize) -> u64 {
        let va = self.next;
        self.next = (va + bytes as u64 + 1).next_multiple_of(REGION_ALIGN);
        va
    }

    fn map(&mut self, bytes: Vec<u8>) -> u64 {
        let va = self.reserve(bytes.len());
        self.mem.regions.push((va, bytes));
        va
    }
}

impl Dispatch {
    /// Where `run_compute` maps each buffer, as `vkGetBufferDeviceAddress`
    /// would say.
    pub fn addresses(&self) -> Vec<u64> {
        let mut l = Layout::new();
        let lens = self.buffers.iter().map(|b| b.data.len());
        lens.map(|n| l.reserve(n)).collect()
    }
}

struct Desc {
    set: u32,
    binding: u32,
    element: u32,
    slots: usize,
    words: Vec<u32>,
}

/// Each buffer's raw descriptor, and each image's followed by its
/// sampler's: an image descriptor fills its slot, so the sampler's starts
/// the next.
fn descriptors(d: &Dispatch, vas: &[u64], views: &[ImageView]) -> Vec<Desc> {
    let bufs = d.buffers.iter().zip(vas).map(|(b, &va)| Desc {
        set: b.set,
        binding: b.binding,
        element: b.element,
        slots: 1,
        words: raw_buffer(va, b.data.len() as u32).to_vec(),
    });
    let images = d.images.iter().zip(views).map(|(im, v)| {
        let mut words = rsrc::image(v).to_vec();
        words.extend(im.sampler.iter().flat_map(rsrc::sampler));
        Desc {
            set: im.set,
            binding: im.binding,
            element: im.element,
            slots: 1 + usize::from(im.sampler.is_some()),
            words,
        }
    });
    bufs.chain(images).collect()
}

fn map_sets(l: &mut Layout, descs: &[Desc]) -> Vec<u64> {
    struct BindingSpan {
        binding: u32,
        offset: usize,
        stride: usize,
    }
    let nsets = descs.iter().map(|x| x.set as usize + 1).max().unwrap_or(0);
    (0..nsets as u32)
        .map(|s| {
            let mine: Vec<&Desc> = descs.iter().filter(|x| x.set == s).collect();
            let mut bindings: Vec<u32> = mine.iter().map(|x| x.binding).collect();
            bindings.sort_unstable();
            bindings.dedup();
            let mut at = Vec::new();
            let mut bytes = 0;
            for &n in &bindings {
                let e = || mine.iter().filter(move |x| x.binding == n);
                let stride = e().map(|x| x.slots * SLOT).max().unwrap_or(0);
                at.push(BindingSpan {
                    binding: n,
                    offset: bytes,
                    stride,
                });
                bytes += e().map(|x| x.element as usize + 1).max().unwrap_or(0) * stride;
            }
            let mut set = vec![0u8; bytes];
            for x in &mine {
                let (base, stride) = at
                    .iter()
                    .find(|a| a.binding == x.binding)
                    .map_or((0, 0), |a| (a.offset, a.stride));
                let off = base + x.element as usize * stride;
                for (k, w) in x.words.iter().enumerate() {
                    set[off + 4 * k..off + 4 * k + 4].copy_from_slice(&w.to_le_bytes());
                }
            }
            l.map(set)
        })
        .collect()
}

fn user_data(sh: &ComputeShader, d: &Dispatch, l: &mut Layout, sets: &[u64]) -> [u32; 16] {
    let mut u = [0u32; 16];
    let mut put = |at: u8, v: u32| {
        if let Some(s) = u.get_mut(usize::from(at)) {
            *s = v;
        }
    };
    let ud = &sh.user_data;
    for (i, sgpr) in ud.sets.iter().enumerate() {
        if let Some(s) = sgpr {
            let va = sets.get(i).copied().unwrap_or(0);
            put(*s, va as u32);
            put(s.saturating_add(1), (va >> 32) as u32);
        }
    }
    if let Some(g) = ud.grid_size {
        for (k, &n) in d.groups.iter().enumerate() {
            put(g.saturating_add(k as u8), n);
        }
    }
    if let Some((at, words)) = pushed(ud.push, &d.push, l) {
        (at..).zip(words).for_each(|(at, w)| put(at, w));
    }
    u
}

fn pushed(loc: PushLoc, push: &[u32], l: &mut Layout) -> Option<(u8, Vec<u32>)> {
    match loc {
        PushLoc::None => None,
        PushLoc::Inline { sgpr, dwords } => {
            let mut words = push.to_vec();
            words.resize(dwords.into(), 0);
            Some((sgpr, words))
        }
        PushLoc::Indirect { sgpr } => {
            let mut bytes: Vec<u8> = push.iter().flat_map(|w| w.to_le_bytes()).collect();
            bytes.resize(bytes.len().max(MAX_PUSH_CONSTANT_BYTES as usize), 0);
            let va = l.map(bytes);
            Some((sgpr, vec![va as u32, (va >> 32) as u32]))
        }
    }
}

struct Config {
    vgprs: usize,
    user_sgprs: usize,
    tgid: [bool; 3],
    tidig: u32,
    lds_bytes: usize,
    scratch: bool,
}

fn config(l: &Launch) -> Result<Config, SimError> {
    let [r1, r2, _] = l.rsrc;
    let threads = l.workgroup.iter().try_fold(1u32, |n, &w| n.checked_mul(w));
    if !threads.is_some_and(|n| (1..=MAX_WORKGROUP).contains(&n)) {
        return Err(SimError::Unsupported(format!(
            "workgroup {:?}",
            l.workgroup
        )));
    }
    if field(r2, d::COMPUTE_PGM_RSRC2_TG_SIZE_EN) != 0 {
        return Err(SimError::Unsupported("the tg_size SGPR".into()));
    }
    // LDS_SIZE counts 512-byte units; gfx10.3+ allocates in 1 KiB
    // (`ac_shader_get_lds_alloc_granularity`).
    let lds = field(r2, d::COMPUTE_PGM_RSRC2_LDS_SIZE) as usize * 512;
    // VGPRS counts blocks of 8 at wave32 and 4 at wave64 (`radv_shader.c:2369`).
    let block = match l.wave {
        WaveSize::W32 => 8,
        WaveSize::W64 => 4,
    };
    Ok(Config {
        vgprs: (field(r1, d::COMPUTE_PGM_RSRC1_VGPRS) as usize + 1) * block,
        user_sgprs: field(r2, d::COMPUTE_PGM_RSRC2_USER_SGPR) as usize,
        tgid: [
            field(r2, d::COMPUTE_PGM_RSRC2_TGID_X_EN) != 0,
            field(r2, d::COMPUTE_PGM_RSRC2_TGID_Y_EN) != 0,
            field(r2, d::COMPUTE_PGM_RSRC2_TGID_Z_EN) != 0,
        ],
        tidig: field(r2, d::COMPUTE_PGM_RSRC2_TIDIG_COMP_CNT),
        lds_bytes: lds.next_multiple_of(1024),
        scratch: field(r2, d::COMPUTE_PGM_RSRC2_SCRATCH_EN) != 0,
    })
}

/// The waves of workgroup `group` at their first instruction: user SGPRs,
/// workgroup ids in ttmp9 and ttmp7 (gfx12, `ac_shader_args.h`), the
/// local id packed x | y << 10 | z << 20 in v0, exec over live lanes.
fn waves(l: &Launch, c: &Config, group: [u32; 3]) -> Vec<Wave> {
    let [wx, wy, wz] = l.workgroup;
    let threads = (wx * wy * wz) as usize;
    let keep = [true, c.tidig >= 1, c.tidig >= 2];
    let lanes = l.wave.lanes() as usize;
    (0..threads.div_ceil(lanes))
        .map(|w| {
            let mut wave = Wave::new(l.wave, c.vgprs, c.scratch);
            for (i, &u) in l.user.iter().enumerate().take(c.user_sgprs) {
                wave.set_sgpr(i as u8, u);
            }
            let id = |k: usize| if c.tgid[k] { group[k] } else { 0 };
            wave.set_sgpr(TTMP9, id(0));
            wave.set_sgpr(TTMP7, id(1) | (id(2) << 16));
            let mut exec = 0u64;
            for lane in 0..lanes {
                let t = (w * lanes + lane) as u32;
                if t as usize >= threads {
                    continue;
                }
                exec |= 1 << lane;
                let xyz = [t % wx, (t / wx) % wy, t / (wx * wy)];
                let packed = (0..3)
                    .filter(|&k| keep[k])
                    .fold(0, |p, k| p | (xyz[k] << (10 * k)));
                wave.set_vgpr(0, lane, packed);
            }
            wave.set_exec(l.wave.mask_dwords(), exec);
            wave
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Run,
    Waiting,
    Done,
}

struct Barrier {
    state: Vec<State>,
    passed: Vec<bool>,
    signals: usize,
}

impl Barrier {
    fn live(&self) -> usize {
        self.state.iter().filter(|s| **s != State::Done).count()
    }

    /// Complete the barrier once every live wave has signalled; waves that
    /// end leave it, so their exit can complete it too.
    fn settle(&mut self) {
        if self.signals == 0 || self.signals < self.live() {
            return;
        }
        self.signals = 0;
        for (s, p) in self.state.iter_mut().zip(&mut self.passed) {
            match *s {
                State::Waiting => *s = State::Run,
                State::Run => *p = true,
                State::Done => {}
            }
        }
    }
}

fn run_wave(w: &mut Wave, prog: &mut Program, env: &mut Env, max: u64) -> Result<Flow, SimError> {
    loop {
        if w.steps >= max {
            return Err(SimError::StepLimit(max));
        }
        match w.step(prog, env)? {
            Flow::Next => {}
            f => return Ok(f),
        }
    }
}

fn run_group(
    waves: &mut [Wave],
    prog: &mut Program,
    env: &mut Env,
    max: u64,
) -> Result<(), SimError> {
    let n = waves.len();
    let mut b = Barrier {
        state: vec![State::Run; n],
        passed: vec![false; n],
        signals: 0,
    };
    while b.state.iter().any(|s| *s != State::Done) {
        let Some(i) = b.state.iter().position(|s| *s == State::Run) else {
            return Err(SimError::Deadlock);
        };
        match run_wave(&mut waves[i], prog, env, max)? {
            Flow::Signal => b.signals += 1,
            Flow::Wait if b.passed[i] => b.passed[i] = false,
            Flow::Wait => b.state[i] = State::Waiting,
            Flow::End | Flow::Next => b.state[i] = State::Done,
            Flow::Jump(va) => {
                return Err(SimError::Unsupported(format!("a jump to {va:#x}")));
            }
        }
        b.settle();
    }
    Ok(())
}

pub struct Launch<'a> {
    pub wave: WaveSize,
    pub code: Code<'a>,
    pub rsrc: [u32; 3],
    pub workgroup: [u32; 3],
    pub user: [u32; 16],
    pub first: [u32; 3],
    pub end: [u32; 3],
    pub max_steps: u64,
}

#[derive(Debug, Default)]
pub struct Notes {
    /// The approximate operations executed (hardware is only specified to
    /// an ulp there), by name.
    pub approximate: Vec<&'static str>,
    /// Byte offsets of instructions that read a register no instruction
    /// had written, where hardware sees leftover contents and this
    /// simulator sees zero.
    pub undefined: Vec<usize>,
}

fn unwritten(bytes: usize) -> Vec<u8> {
    let dwords = (0..bytes / 4).map(|at| exec::leftover(at, 0));
    dwords.flat_map(u32::to_le_bytes).collect()
}

pub fn launch(l: &Launch, mem: &mut dyn Space) -> Result<Notes, SimError> {
    let c = config(l)?;
    let fp = valu::Fp::from_float_mode(field(l.rsrc[0], d::COMPUTE_PGM_RSRC1_FLOAT_MODE))?;
    let mut prog = Program::new(l.code, fp);
    let mut notes = Notes::default();
    let ids = |k: usize| l.first[k]..l.end[k];
    for id in ids(2).flat_map(|z| ids(1).flat_map(move |y| ids(0).map(move |x| [x, y, z]))) {
        let mut lds = unwritten(c.lds_bytes);
        let mut env = Env::new(&mut *mem, &mut lds, &mut notes.approximate);
        let mut ws = waves(l, &c, id);
        run_group(&mut ws, &mut prog, &mut env, l.max_steps)?;
        notes
            .undefined
            .extend(ws.iter().filter_map(|w| w.undefined.get()));
    }
    notes.undefined.sort_unstable();
    notes.undefined.dedup();
    Ok(notes)
}

pub fn run_compute(sh: &ComputeShader, d: &Dispatch) -> Result<Output, SimError> {
    let mut l = Layout::new();
    let vas: Vec<u64> = d.buffers.iter().map(|b| l.map(b.data.clone())).collect();
    let (mut surfaces, mut views) = (Vec::new(), Vec::new());
    for im in &d.images {
        let surface = image::Tsharp::parse(rsrc::image(&ImageView { va: 0, ..im.view }))?;
        let va = l.map(surface.place(&im.texels)?);
        views.push(ImageView { va, ..im.view });
        surfaces.push(surface);
    }
    let sets = map_sets(&mut l, &descriptors(d, &vas, &views));
    let code = l.map(sh.code.iter().flat_map(|w| w.to_le_bytes()).collect());
    let launched = Launch {
        wave: sh.wave,
        code: Code::At(code),
        rsrc: sh.rsrc,
        workgroup: sh.workgroup,
        user: user_data(sh, d, &mut l, &sets),
        first: [0; 3],
        end: d.groups,
        max_steps: d.max_steps,
    };
    let notes = launch(&launched, &mut l.mem)?;
    let mut kept = l
        .mem
        .regions
        .drain(..d.buffers.len() + d.images.len())
        .map(|r| r.1);
    let buffers = kept.by_ref().take(d.buffers.len()).collect();
    Ok(Output {
        buffers,
        images: (kept.zip(&surfaces))
            .map(|(mem, surface)| surface.gather(&mem))
            .collect(),
        approximate: notes.approximate,
        undefined: notes.undefined,
    })
}

#[cfg(test)]
mod tests {
    use stel_compiler::{BindingDesc, BindingKind, PipelineLayoutDesc, SetLayoutDesc};

    use super::*;

    /// Two waves per workgroup meet at a barrier to reverse 64 words
    /// through LDS: user SGPRs, ttmp9, v0, raw buffers, LDS and the
    /// barrier all have to be right for the words to land reversed.
    #[test]
    fn lds_reverse_reverses_each_workgroup() {
        let spv = include_bytes!("../../compiler/tests/shaders/lds_reverse.spv");
        let words: Vec<u32> = spv
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let binding = |b| BindingDesc {
            binding: b,
            kind: BindingKind::SingleSlot,
            count: 1,
        };
        let layout = PipelineLayoutDesc {
            sets: vec![SetLayoutDesc {
                bindings: vec![binding(0), binding(1)],
            }],
            push_bytes: 0,
        };
        let sh = stel_compiler::compile_compute(
            &words,
            "main",
            &Default::default(),
            &layout,
            WaveSize::W32,
        )
        .unwrap();
        let src: Vec<u8> = (0..256u32)
            .flat_map(|i| (i * 7 + 1).to_le_bytes())
            .collect();
        let buf = |binding, data| Buffer {
            set: 0,
            binding,
            element: 0,
            data,
        };
        let d = Dispatch {
            groups: [4, 1, 1],
            buffers: vec![buf(0, src), buf(1, vec![0; 1024])],
            images: vec![],
            push: vec![],
            max_steps: 1 << 16,
        };
        let out = run_compute(&sh, &d).unwrap();
        let got: Vec<u32> = out.buffers[1]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| u32::from_le_bytes(*c))
            .collect();
        let want: Vec<u32> = (0..256u32).map(|i| (i ^ 63) * 7 + 1).collect();
        assert_eq!(got, want);
        assert!(out.undefined.is_empty());
    }

    fn run(code: &[u32], wave: WaveSize, blocks: u32) -> Result<Output, SimError> {
        let sh = ComputeShader {
            wave,
            code: code.to_vec(),
            exec_size: size_of_val(code),
            rsrc: [0xc0 << 12 | (blocks - 1), 0, 0],
            resource_limits: 0,
            workgroup: [1, 1, 1],
            user_data: Default::default(),
            lds_bytes: 0,
            scratch_bytes_per_wave: 0,
            num_sgprs: 0,
            num_vgprs: 5,
        };
        let d = Dispatch {
            groups: [1, 1, 1],
            buffers: vec![],
            images: vec![],
            push: vec![],
            max_steps: 1000,
        };
        run_compute(&sh, &d)
    }

    const S_ENDPGM: u32 = 0xbfb0_0000;

    #[test]
    fn an_endless_loop_stops_at_the_step_bound() {
        let s_branch_self = 0xbfa0_ffff;
        let stopped = run(&[s_branch_self], WaveSize::W32, 1).unwrap_err();
        assert_eq!(stopped, SimError::StepLimit(1000));
    }

    #[test]
    fn a_wave_of_64_is_given_its_vgprs_four_to_the_block() {
        let v_mov_v4_0 = 0x7e08_0280;
        let code = [v_mov_v4_0, S_ENDPGM];
        run(&code, WaveSize::W32, 1).unwrap();
        run(&code, WaveSize::W64, 2).unwrap();
        let past = run(&code, WaveSize::W64, 1).unwrap_err();
        let SimError::Unsupported(why) = past else {
            panic!("{past:?}");
        };
        assert!(why.contains("v4 beyond the 4 allocated vgprs"), "{why}");
    }

    #[test]
    fn what_nothing_wrote_is_told_of_where_it_matters() {
        let told = |code: &[u32]| {
            let out = run(&[code, &[S_ENDPGM]].concat(), WaveSize::W32, 1);
            out.unwrap().undefined
        };
        let [no_lane_on, every_lane_on, lanes_from_s40] = [0xbefe_0080, 0xbefe_00c1, 0xbefe_0028];
        let move_s5_s40 = 0xbe85_0028;
        let [s8_of_s40, s8_of_s5, s3_of_s8] = [0x8008_8128, 0x8008_8105, 0x8003_8308];
        let s_cbranch_scc1 = 0xbfa2_0000;

        assert_eq!(told(&[s8_of_s40]), [0]);
        assert_eq!(told(&[move_s5_s40]), [0; 0]);
        assert_eq!(told(&[move_s5_s40, s8_of_s5]), [4]);
        assert_eq!(told(&[no_lane_on, s8_of_s40]), [0; 0]);
        assert_eq!(
            told(&[no_lane_on, s8_of_s40, every_lane_on, s3_of_s8]),
            [12]
        );
        assert_eq!(told(&[no_lane_on, s8_of_s40, s_cbranch_scc1]), [8]);
        assert_eq!(told(&[lanes_from_s40]), [0]);
        assert_eq!(told(&[no_lane_on, lanes_from_s40]), [4]);

        let v1_of = |lane: u32, from: u32| [0xd761_0001, from | lane << 9];
        let s5_of_v1 = [0xd760_0005, 0x0001_0701];
        let [three, s41] = [0x83, 0x29];
        let stored = v1_of(three, 0x28);
        let both = [stored, s5_of_v1].concat();
        for on in [no_lane_on, every_lane_on] {
            assert_eq!(told(&[&[on][..], &both].concat()), [0; 0]);
            let used = [&[on][..], &both, &[every_lane_on, s8_of_s5]].concat();
            assert_eq!(told(&used), [24]);
        }
        let known = [v1_of(three, 0x81), s5_of_v1].concat();
        assert_eq!(told(&[&known[..], &[s8_of_s5]].concat()), [0; 0]);
        assert_eq!(told(&v1_of(s41, 0x81)), [0]);
    }
}
