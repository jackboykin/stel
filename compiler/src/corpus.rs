use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};
use std::process::Command;

use crate::spirv::{SpvInst, decode_fn_inst};
use crate::spirv_operands::op_shape;
use crate::tests::{scratch, words};
use crate::{
    BindingDesc, BindingKind, CompileError, PipelineLayoutDesc, SetLayoutDesc, Spec, SpecEntry,
    compile_compute, compile_pixel, compile_vertex, spirv_defs as spv,
};

struct Case {
    name: String,
    stage: String,
    entry: String,
    layout: PipelineLayoutDesc,
    spec: Vec<SpecEntry>,
    data: Vec<u8>,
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
            let spirv = words(&std::fs::read(p.with_extension("spv")).unwrap());
            let name = p.file_stem().unwrap().to_string_lossy().into_owned();
            parse(name, &text, spirv)
        })
        .collect();
    cases.sort_by(|a, b| a.name.cmp(&b.name));
    cases
}

fn parse(name: String, text: &str, spirv: Vec<u32>) -> Case {
    let mut case = Case {
        name,
        stage: String::new(),
        entry: String::new(),
        layout: PipelineLayoutDesc::default(),
        spec: Vec::new(),
        data: Vec::new(),
        spirv,
    };
    for line in text.lines() {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        let nums = || rest.split(' ').map(|w| w.parse::<u32>().unwrap());
        match key {
            "stage" => case.stage = rest.to_string(),
            "entry" => case.entry = rest.to_string(),
            "push" => case.layout.push_bytes = rest.parse().unwrap(),
            "set" => case.layout.sets.push(SetLayoutDesc::default()),
            "binding" => {
                let [binding, kind, count] = rest.split(' ').collect::<Vec<_>>()[..] else {
                    panic!("{}: {line}", case.name);
                };
                let kind = match kind {
                    "SingleSlot" => BindingKind::SingleSlot,
                    "CombinedImageSampler" => BindingKind::CombinedImageSampler,
                    _ => panic!("{}: {line}", case.name),
                };
                let set = case.layout.sets.last_mut().unwrap();
                set.bindings.push(BindingDesc {
                    binding: binding.parse().unwrap(),
                    kind,
                    count: count.parse().unwrap(),
                });
            }
            "spec" => {
                let [id, offset, size] = nums().collect::<Vec<_>>()[..] else {
                    panic!("{}: {line}", case.name);
                };
                case.spec.push(SpecEntry { id, offset, size });
            }
            "data" => {
                let hex = rest.as_bytes().chunks(2);
                let byte = |c: &[u8]| u8::from_str_radix(core::str::from_utf8(c).unwrap(), 16);
                case.data = hex.map(|c| byte(c).unwrap()).collect();
            }
            _ => panic!("{}: {line}", case.name),
        }
    }
    case
}

fn compile(case: &Case, spirv: &[u32]) -> Result<(), CompileError> {
    let spec = Spec {
        entries: &case.spec,
        data: &case.data,
    };
    let (entry, layout) = (case.entry.as_str(), &case.layout);
    match case.stage.as_str() {
        "compute" => compile_compute(spirv, entry, &spec, layout).map(drop),
        "vertex" => compile_vertex(spirv, entry, &spec, layout).map(drop),
        "pixel" => compile_pixel(spirv, entry, &spec, layout).map(drop),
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
