use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use alloc::{format, vec};
use std::process::Command;

use crate::case::Pipeline;
use crate::spirv::{SpvInst, decode_fn_inst};
use crate::spirv_operands::op_shape;
use crate::tests::{compile_glsl_stage, scratch, words};
use crate::{
    CompileError, Regs, WaveSize, compile_compute, compile_pixel, compile_vertex, spirv_defs as spv,
};

const FAULTS: u64 = 64;
const SMALL: usize = 700;

struct Case {
    name: String,
    pipeline: Pipeline,
    spirv: Vec<u32>,
}

fn corpus() -> Vec<Case> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
    let mut cases: Vec<Case> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "case"))
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            Case {
                pipeline: Pipeline::parse(&text).unwrap_or_else(|e| panic!("{name}: {e}")),
                spirv: words(&std::fs::read(p.with_extension("spv")).unwrap()),
                name,
            }
        })
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    cases
}

fn compile(case: &Case, spirv: &[u32]) -> Result<(), CompileError> {
    compile_at(case, spirv, WaveSize::W32)
}

fn compile_at(case: &Case, spirv: &[u32], wave: WaveSize) -> Result<(), CompileError> {
    let p = &case.pipeline;
    let (entry, spec) = (p.entry.as_str(), &p.spec());
    let layout = &p.layout;
    match p.stage.as_str() {
        "compute" => compile_compute(spirv, entry, spec, layout, wave).map(drop),
        "vertex" => compile_vertex(spirv, entry, spec, layout).map(drop),
        "pixel" => compile_pixel(spirv, entry, spec, layout).map(drop),
        s => panic!("{}: a stage named {s}", case.name),
    }
}

fn valid(spirv: &[u32]) -> bool {
    let path = scratch("spv");
    let bytes: Vec<u8> = spirv.iter().flat_map(|w| w.to_le_bytes()).collect();
    std::fs::write(&path, bytes).unwrap();
    let out = Command::new("spirv-val")
        .args(["--target-env", "vulkan1.3", "--scalar-block-layout"])
        .arg(&path)
        .output()
        .unwrap_or_else(|e| panic!("spirv-val: {e}; run the tests inside `nix develop`"));
    std::fs::remove_file(&path).unwrap();
    out.status.success()
}

#[derive(Clone, Copy)]
struct Site {
    pc: usize,
    k: usize,
    id: u32,
    ty: u32,
    at: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RawInst {
    pc: usize,
    count: usize,
    op: u16,
}

fn insts(m: &[u32]) -> impl Iterator<Item = RawInst> + '_ {
    let mut pc = 5;
    core::iter::from_fn(move || {
        let w = *m.get(pc)?;
        let at = pc;
        let count = (w >> 16) as usize;
        pc += count;
        Some(RawInst {
            pc: at,
            count,
            op: w as u16,
        })
    })
}

fn decode(m: &[u32], pc: usize, count: usize, op: u16) -> SpvInst {
    decode_fn_inst(op, op_shape(op).unwrap(), &m[pc + 1..pc + count]).unwrap()
}

fn sites(m: &[u32]) -> Vec<Site> {
    let mut types = vec![None; m[3] as usize];
    for RawInst { pc, op, .. } in insts(m) {
        let shape = op_shape(op).unwrap();
        if shape.has_type && shape.has_result && op != spv::OPFUNCTION {
            types[m[pc + 2] as usize] = Some(m[pc + 1]);
        }
    }
    let mut out = Vec::new();
    let (mut in_block, mut prev) = (false, (0, 0));
    for RawInst { pc, count, op } in insts(m) {
        match op {
            spv::OPLABEL => in_block = true,
            spv::OPFUNCTIONEND => in_block = false,
            spv::OPPHI | spv::OPVARIABLE => {}
            _ if in_block => {
                let at = match prev {
                    (at, spv::OPSELECTIONMERGE | spv::OPLOOPMERGE) => at,
                    _ => pc,
                };
                let mut k = 0;
                decode(m, pc, count, op).visit_id_operands(|id| {
                    if let Some(ty) = types[id as usize] {
                        out.push(Site { pc, k, id, ty, at });
                    }
                    k += 1;
                });
            }
            _ => {}
        }
        prev = (pc, op);
    }
    out
}

fn copied(m: &[u32], sites: &[Site]) -> Vec<u32> {
    let mut v = m[..5].to_vec();
    let mut next = m[3];
    let (mut made, mut taken) = (0, 0);
    let mut given = BTreeMap::new();
    for RawInst { pc, count, op } in insts(m) {
        let before = sites[made..].iter().take_while(|s| s.at == pc);
        for s in before {
            v.extend([4 << 16 | u32::from(spv::OPCOPYOBJECT), s.ty, next, s.id]);
            given.insert((s.pc, s.k), next);
            next += 1;
            made += 1;
        }
        let n = sites[taken..].iter().take_while(|s| s.pc == pc).count();
        if n == 0 {
            v.extend_from_slice(&m[pc..pc + count]);
            continue;
        }
        taken += n;
        let mut inst = decode(m, pc, count, op);
        let mut k = 0;
        inst.map_id_operands(|id| {
            if let Some(&c) = given.get(&(pc, k)) {
                *id = c;
            }
            k += 1;
        });
        let head = v.len();
        v.push(0);
        v.extend(inst.ty);
        v.extend(inst.result);
        v.extend(&inst.operands);
        v[head] = ((v.len() - head) as u32) << 16 | u32::from(op);
    }
    v[3] = next;
    v
}

fn refused(case: &Case, m: &[u32], sites: &[Site], bad: &mut Vec<String>) -> bool {
    let v = copied(m, sites);
    let Err(e) = compile(case, &v) else {
        return false;
    };
    if let [_, _, ..] = sites {
        let (a, b) = sites.split_at(sites.len() / 2);
        let (a, b) = (refused(case, m, a, bad), refused(case, m, b, bad));
        if a || b {
            return true;
        }
    }
    if valid(&v) {
        let what = match sites {
            [s] => format!("of %{} for operand {} at word {}", s.id, s.k, s.pc),
            _ => format!("at each of {} sites", sites.len()),
        };
        bad.push(format!("{}: a copy {what}: {e}", case.name));
    }
    true
}

fn kept(case: &Case) -> Option<String> {
    if let Err(e) = compile(case, &case.spirv) {
        return Some(format!("{}: {e}", case.name));
    }
    assert!(
        valid(&case.spirv),
        "{}: spirv-val refuses it as kept",
        case.name
    );
    None
}

fn spelled(case: &Case) -> Vec<String> {
    let (m, mut bad) = (&case.spirv, Vec::new());
    let sites = sites(m);
    if compile(case, &copied(m, &sites)).is_err() && compile(case, m).is_ok() {
        refused(case, m, &sites, &mut bad);
    }
    bad
}

#[test]
fn every_spelling_of_a_kept_shader_compiles() {
    let cases = corpus();
    assert!(!cases.is_empty(), "no corpus");
    let bad: Vec<String> = std::thread::scope(|s| {
        let kept = cases
            .iter()
            .map(|c| s.spawn(|| kept(c).into_iter().collect::<Vec<_>>()));
        let spelled = cases.iter().map(|c| s.spawn(|| spelled(c)));
        let runs: Vec<_> = kept.chain(spelled).collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_kept_shader_compiles_under_any_cap() {
    let caps = [(16, 256), (24, 64)];
    let mut cases = corpus();
    let bad: Vec<String> = std::thread::scope(|s| {
        let runs: Vec<_> = (cases.iter_mut())
            .map(|c| {
                s.spawn(move || {
                    let refused = |&(sgprs, vgprs): &(u8, u16)| {
                        c.pipeline.regs = Regs { sgprs, vgprs };
                        let e = compile(c, &c.spirv).err()?;
                        Some(format!("{} at {sgprs},{vgprs}: {}", c.name, e.msg))
                    };
                    caps.iter().filter_map(refused).collect::<Vec<_>>()
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

fn mangled(m: &[u32], seed: u64) -> Vec<u32> {
    let mut state = seed;
    let mut pick = |n: usize| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (state ^ state >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ z >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ z >> 31) % n as u64) as usize
    };
    let mut out = m.to_vec();
    let (a, b) = (5 + pick(m.len() - 5), 5 + pick(m.len() - 5));
    match pick(5) {
        0 => out[a] ^= 1 << pick(4),
        1 => out[a] ^= 1 << pick(32),
        2 => out.swap(a, b),
        3 => out[a] = m[b],
        _ => out.truncate(a),
    }
    out
}

const GRID: &str = "#version 450
layout(local_size_x = 8, local_size_y = 4) in;
layout(set = 0, binding = 0) buffer Data { uint n; vec4 v[]; } data;
void main() {
    uvec3 id = gl_GlobalInvocationID;
    uint at = id.x + 8 * id.y;
    vec4 sum = vec4(0);
    for (uint k = 0; k < data.n; k++) {
        sum += data.v[k].yxwz * float(k);
    }
    if (at < data.n) {
        data.v[at] = mix(sum, data.v[at], 0.5);
    }
}
";

#[test]
fn a_mangled_shader_never_panics() {
    let grid = Case {
        name: String::from("grid"),
        pipeline: Pipeline::parse("stage compute\nentry main\nset\nbinding 0 SingleSlot 1")
            .unwrap(),
        spirv: compile_glsl_stage("comp", GRID),
    };
    assert_eq!(compile_at(&grid, &grid.spirv, WaveSize::W64), Ok(()));
    let cases = corpus();
    let small = cases.iter().filter(|c| c.spirv.len() < SMALL).step_by(4);
    let mangle = |case: &Case| {
        let waves: &[WaveSize] = match case.pipeline.stage.as_str() {
            "compute" => &[WaveSize::W32, WaveSize::W64],
            _ => &[WaveSize::W32],
        };
        for seed in 0..FAULTS {
            let m = mangled(&case.spirv, seed);
            waves
                .iter()
                .for_each(|&wave| drop(compile_at(case, &m, wave)));
        }
    };
    std::thread::scope(|s| {
        for case in small.chain([&grid]) {
            s.spawn(|| mangle(case));
        }
    });
}
