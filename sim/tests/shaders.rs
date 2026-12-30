#![cfg(test)]

mod address;
mod coop;
mod copy;
mod fetch;
mod flow;
mod geometry;
mod launch;
mod layout;
mod programs;
mod push;
mod scratch;
mod shared;
mod subgroup;
mod texel;
mod uniform;

use std::collections::HashMap;
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use stel_compiler::gfx12::decode::{Op, insts};
use stel_compiler::{
    BindingDesc, BindingKind, ComputeShader, PipelineLayoutDesc, Regs, SetLayoutDesc, Spec,
    SpecEntry, WaveSize, compile_compute,
};
use stel_core::gc::v12_0_regs as r;
use stel_core::gc::v12_0_rsrc::{ImageView, Swizzle, border_swizzle};
use stel_core::gc::v12_0_surface::Tiling;
use stel_interp::Case;
use stel_sim::{Buffer, Dispatch, Image, Output, run_compute};

pub(crate) const LANES: usize = 64;

pub(crate) fn words(bytes: &[u8]) -> Vec<u32> {
    let words = bytes.as_chunks::<4>().0.iter();
    words.map(|c| u32::from_le_bytes(*c)).collect()
}

pub(crate) fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_le_bytes()).collect()
}

pub(crate) fn dispatch(groups: [u32; 3], buffers: Vec<Vec<u8>>, push: Vec<u32>) -> Dispatch {
    let buffer = |(binding, data)| Buffer {
        set: 0,
        binding,
        element: 0,
        data,
    };
    Dispatch {
        groups,
        buffers: (0..).zip(buffers).map(buffer).collect(),
        images: vec![],
        push,
        max_steps: 5_000_000,
    }
}

pub(crate) fn image(
    binding: u32,
    (format, swizzle): (u32, [Swizzle; 4]),
    dim: u32,
    [width, height, layers]: [u32; 3],
    texels: Vec<u8>,
) -> Image {
    let view = ImageView {
        va: 0,
        tiling: Tiling::Swizzle64K2d,
        format,
        swizzle,
        border_swizzle: border_swizzle(swizzle),
        dim,
        width,
        height,
        samples: 1,
        levels: 1,
        base_level: 0,
        last_level: 0,
        base_layer: 0,
        last_layer: layers - 1,
        uav3d: dim == r::SQ_RSRC_IMG_3D,
        no_edge_clamp: false,
        pitch: None,
    };
    Image {
        set: 0,
        binding,
        element: 0,
        view,
        sampler: None,
        texels,
    }
}

fn built(tool: &str, args: &[&str], source: &str) -> Vec<u32> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = std::env::temp_dir().join(format!("stel_sim_{}_{n}.spv", std::process::id()));
    let made = Command::new(tool)
        .args(args)
        .arg("-o")
        .arg(&at)
        .arg(source)
        .output();
    let made = made.unwrap_or_else(|e| panic!("{tool}: {e}"));
    let said = String::from_utf8_lossy(&made.stdout);
    assert!(made.status.success(), "{tool} {source}: {said}");
    let spv = std::fs::read(&at).unwrap();
    std::fs::remove_file(&at).unwrap();
    words(&spv)
}

pub(crate) fn module(name: &str) -> Arc<Vec<u32>> {
    let target = match name.trim_end_matches("_o") {
        "flow/runtime" | "flow/repack" => "vulkan1.2",
        "flow/notuni" | "flow/longwide" | "flow/narrowwide" | "flow/specwide" => "vulkan1.1",
        name if name.starts_with("address/") => "vulkan1.2",
        name if name.starts_with("coop/") => "vulkan1.3",
        name if name.starts_with("subgroup/") || name.starts_with("uniform/") => "vulkan1.1",
        _ => "vulkan1.0",
    };
    type Made = Arc<OnceLock<Arc<Vec<u32>>>>;
    static MODULES: LazyLock<Mutex<HashMap<String, Made>>> = LazyLock::new(Mutex::default);
    let slot = MODULES
        .lock()
        .unwrap()
        .entry(name.into())
        .or_default()
        .clone();
    let make = || {
        let path = |name| format!("{}/tests/{name}", env!("CARGO_MANIFEST_DIR"));
        let text = path(format!("{name}.spvasm"));
        if std::fs::exists(&text).unwrap() {
            return built("spirv-as", &["--target-env", target], &text);
        }
        let args = ["-V", "--target-env", target, "-Os"];
        let small = name.ends_with("_o");
        let source = path(format!("{}.comp", name.trim_end_matches("_o")));
        built("glslangValidator", &args[..3 + usize::from(small)], &source)
    };
    slot.get_or_init(|| Arc::new(make())).clone()
}

/// Shaders that read a register nothing has written.
const UNWRITTEN: [&str; 2] = ["coop/halves", "subgroup/rows"];

pub(crate) struct Shader {
    pub(crate) name: String,
    spv: Arc<Vec<u32>>,
    layout: PipelineLayoutDesc,
    given: Option<u32>,
    waves: Vec<WaveSize>,
    made: [[OnceLock<ComputeShader>; 3]; 2],
}

impl Shader {
    pub(crate) fn new(name: &str, buffers: usize, push_bytes: u32) -> Shader {
        let kinds = vec![BindingKind::SingleSlot; buffers];
        Shader::of(name, module(name), &kinds, push_bytes)
    }

    pub(crate) fn of(
        name: &str,
        spv: Arc<Vec<u32>>,
        kinds: &[BindingKind],
        push_bytes: u32,
    ) -> Shader {
        let binding = |(binding, &kind)| BindingDesc {
            binding,
            kind,
            count: 1,
        };
        let bindings: Vec<_> = (0..).zip(kinds).map(binding).collect();
        let sets = if bindings.is_empty() {
            vec![]
        } else {
            vec![SetLayoutDesc { bindings }]
        };
        Shader {
            name: name.into(),
            spv,
            layout: PipelineLayoutDesc { sets, push_bytes },
            given: None,
            waves: WaveSize::BOTH.to_vec(),
            made: Default::default(),
        }
    }

    pub(crate) fn glsl(name: &str, source: &str, kinds: &[BindingKind]) -> Shader {
        let at = std::env::temp_dir().join(format!("stel_sim_{}_{name}.comp", std::process::id()));
        std::fs::write(&at, source).unwrap();
        let args = ["-V", "--target-env", "vulkan1.2"];
        let spv = built("glslangValidator", &args, &at.to_string_lossy());
        std::fs::remove_file(&at).unwrap();
        Shader::of(name, Arc::new(spv), kinds, 0)
    }

    pub(crate) fn given(mut self, value: u32) -> Shader {
        self.given = Some(value);
        self
    }

    pub(crate) fn at(mut self, wave: WaveSize) -> Shader {
        self.waves = vec![wave];
        self.given(wave.lanes())
    }

    fn compiled(&self, wave: WaveSize, budget: usize) -> &ComputeShader {
        let regs = self.budgets(wave)[budget];
        let entries = [SpecEntry {
            id: 0,
            offset: 0,
            size: 4,
        }];
        let data = self.given.unwrap_or(0).to_le_bytes();
        let spec = Spec {
            entries: &entries[..usize::from(self.given.is_some())],
            data: &data,
            regs,
            ..Spec::default()
        };
        self.made[usize::from(wave == WaveSize::W64)][budget].get_or_init(|| {
            compile_compute(&self.spv, "main", &spec, &self.layout, wave)
                .unwrap_or_else(|e| panic!("{} {wave:?} {regs:?}: {e}", self.name))
        })
    }

    pub(crate) fn each(&self) -> Vec<&ComputeShader> {
        self.waves.iter().map(|&w| self.compiled(w, 0)).collect()
    }

    pub(crate) fn ops(&self) -> Vec<Vec<Op>> {
        let ops = |sh: &ComputeShader| {
            let each = insts(&sh.code[..sh.exec_size / 4]);
            let each = each.map(|i| i.unwrap_or_else(|e| panic!("{}: {e}", self.name)));
            each.map(|(_, i)| i.op).collect()
        };
        self.each().into_iter().map(ops).collect()
    }

    /// All registers, then few enough scalars to force moves, then few enough
    /// vectors to force spills. `flow/long` and `subgroup/rows` need the most.
    fn budgets(&self, wave: WaveSize) -> [Regs; 3] {
        let regs = |sgprs, vgprs| Regs { sgprs, vgprs };
        let sgprs = if wave == WaveSize::W64 { 22 } else { 16 };
        let vgprs = match self.name.as_str() {
            "subgroup/rows" => 64,
            "through_a_rotation" => 96,
            _ => 32,
        };
        [Regs::default(), regs(sgprs, 256), regs(sgprs, vgprs)]
    }

    pub(crate) fn run(&self, d: &Dispatch) -> Output {
        self.held(d, |_| None)
    }

    fn held(&self, d: &Dispatch, wrong: impl Fn(&Output) -> Option<String>) -> Output {
        let mut first: Option<Output> = None;
        for &wave in &self.waves {
            for (budget, regs) in self.budgets(wave).iter().enumerate() {
                let label = || {
                    format!(
                        "{} given {:x?} push {:x?} {wave:?} {regs:?}",
                        self.name, self.given, d.push
                    )
                };
                let out = run_compute(self.compiled(wave, budget), d);
                let out = out.unwrap_or_else(|e| panic!("{}: {e}", label()));
                let read = out.undefined.is_empty() || UNWRITTEN.contains(&self.name.as_str());
                assert!(read, "{}: unwritten at {:?}", label(), out.undefined);
                if let Some(why) = wrong(&out) {
                    panic!("{}: {why}", label());
                }
                let Some(first) = &first else {
                    first = Some(out);
                    continue;
                };
                assert!(
                    out.buffers == first.buffers,
                    "{}: not the first answer",
                    label()
                );
                assert!(
                    out.images == first.images,
                    "{}: not the first image",
                    label()
                );
            }
        }
        first.unwrap()
    }
}

pub(crate) fn right(name: &str, case: &Case) -> Shader {
    let first = &case.inputs[0];
    let kinds = vec![BindingKind::SingleSlot; first.buffers.len()];
    let push_bytes = size_of_val(&first.push[..]) as u32;
    let mut sh = Shader::of(name, Arc::new(case.spv.clone()), &kinds, push_bytes);
    sh.given = case.given;
    for (on, answer) in case.answers() {
        let d = dispatch(case.groups, on.buffers.clone(), on.push.clone());
        sh.held(&d, |left| answer.wrong(&left.buffers));
    }
    sh
}

pub(crate) fn run(name: &str, groups: [u32; 3], slots: usize, wave: WaveSize) -> Vec<u32> {
    let sh = Shader::new(name, 1, 0).at(wave);
    let d = dispatch(groups, vec![vec![0xee; slots * 4]], vec![]);
    words(&sh.run(&d).buffers[0])
}
