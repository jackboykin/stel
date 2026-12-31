use stel_compiler::{
    PipelineLayoutDesc, Regs, Source, Spec, VertexShader, compile_geometry, compile_vertex,
};
use stel_sim::ngg::{Given, Primitive, Subgroup, Vertex, run_subgroup};

use super::{built, words};

pub(crate) fn stage(ext: &str, source: &str) -> Vec<u32> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let at = std::env::temp_dir().join(format!("stel_ngg_{}_{n}.{ext}", std::process::id()));
    std::fs::write(&at, format!("#version 450\n{source}")).unwrap();
    let made = built("glslangValidator", &["-V"], at.to_str().unwrap());
    std::fs::remove_file(&at).unwrap();
    made
}

const VERT: &str = "
layout(location = 0) out vec4 color;
layout(location = 2) out float beside[2];
void main() {
    float v = float(gl_VertexIndex);
    gl_Position = vec4(v, gl_InstanceIndex, 0, 1);
    color = v * vec4(1, 2, 3, 4);
    beside[0] = v + 100;
    beside[1] = v + 200;
}";

pub(crate) fn spec(regs: &str) -> Spec<'static> {
    Spec {
        regs: Regs::parse(regs).unwrap(),
        ..Spec::default()
    }
}

fn compile(geom: &str, spec: Spec) -> VertexShader {
    let (vs, gs) = (stage("vert", VERT), stage("geom", geom));
    let of = |spirv| Source {
        spirv,
        entry: "main",
        spec,
    };
    let layout = PipelineLayoutDesc {
        push_bytes: 16,
        ..PipelineLayoutDesc::default()
    };
    compile_geometry(&of(&vs), &of(&gs), &layout).unwrap()
}

pub(crate) fn list(count: u32, n: u32, step: u32) -> Subgroup {
    let prims = (0..count).map(|p| Primitive {
        verts: (p * step..p * step + n).collect(),
        id: p + 40,
    });
    let verts = if count == 0 {
        0
    } else {
        (count - 1) * step + n
    };
    Subgroup {
        verts: (0..verts).map(|v| [v, 0]).collect(),
        prims: prims.collect(),
        ..Subgroup::default()
    }
}

pub(crate) fn run(sh: &VertexShader, s: &Subgroup) -> Given {
    let given = run_subgroup(sh, s).unwrap();
    assert_eq!(given.undefined, [0usize; 0], "reads what nothing wrote");
    let last_wave_first = Subgroup {
        last_wave_first: true,
        ..s.clone()
    };
    let turned = run_subgroup(sh, &last_wave_first).unwrap();
    assert_eq!(turned.drawn(), given.drawn());
    assert_eq!((&turned.xfb, turned.counts), (&given.xfb, given.counts));
    given
}

fn xs(prims: &[Vec<Vertex>]) -> Vec<Vec<u32>> {
    let x = |v: &Vertex| v.position[0] as u32;
    prims.iter().map(|p| p.iter().map(x).collect()).collect()
}

fn floats(p: [u32; 4]) -> [f32; 4] {
    p.map(f32::from_bits)
}

fn triangles(strip: &[u32]) -> Vec<Vec<u32>> {
    let each = strip.windows(3).enumerate();
    each.map(|(k, w)| match k % 2 {
        0 => vec![w[0], w[1], w[2]],
        _ => vec![w[0], w[2], w[1]],
    })
    .collect()
}

const PASS: &str = "
layout(triangles) in;
layout(triangle_strip, max_vertices = 3) out;
layout(location = 0) in vec4 color[];
layout(location = 2) in float beside[][2];
layout(location = 1) out vec4 out_color;
layout(location = 5) out vec2 out_beside;
void main() {
    for (int i = 0; i < 3; i++) {
        gl_Position = gl_in[i].gl_Position;
        out_color = color[i];
        out_beside = vec2(beside[i][1], beside[i][0]);
        gl_PointSize = 3.0;
        EmitVertex();
    }
}";

#[test]
fn triangles_go_through_with_all_their_vertices_carry() {
    for regs in [",", "24,", ",24"] {
        let sh = compile(PASS, spec(regs));
        for count in [1, 7, 42, 64] {
            let s = list(count, 3, 1);
            let drawn = run(&sh, &s).drawn();
            let want: Vec<Vec<u32>> = (0..count).map(|p| vec![p, p + 1, p + 2]).collect();
            assert_eq!(xs(&drawn), want);
            for v in drawn.iter().flatten() {
                let x = v.position[0];
                assert_eq!(v.position, [x, 0.0, 0.0, 1.0]);
                assert_eq!(floats(v.params[0]), [x, 2.0 * x, 3.0 * x, 4.0 * x]);
                assert_eq!(floats(v.params[1])[..2], [x + 200.0, x + 100.0]);
            }
        }
    }
}

const STRIPS: &str = "
layout(points) in;
layout(OUT, max_vertices = 9) out;
layout(location = 0) out vec4 color;
void main() {
    int id = gl_PrimitiveIDIn, base = 100 * int(gl_in[0].gl_Position.x);
    int n = 0;
    for (int strip = 0; strip < id % 4; strip++) {
        for (int k = 0; k < (id / 4 + strip) % 6; k++) {
            gl_Position = vec4(base + n, 0, 0, 1);
            color = vec4(n);
            n++;
            EmitVertex();
            if (n == 9) return;
        }
        EndPrimitive();
    }
}";

fn strips(p: u32) -> Vec<Vec<u32>> {
    let (id, mut n) = (p + 40, 0);
    let mut out = Vec::new();
    for strip in 0..id % 4 {
        let mut one = Vec::new();
        for _ in 0..(id / 4 + strip) % 6 {
            if n < 9 {
                one.push(100 * p + n);
                n += 1;
            }
        }
        out.push(one);
    }
    out
}

#[test]
fn strips_that_differ_between_lanes_are_drawn_in_order() {
    type Split = fn(&[u32]) -> Vec<Vec<u32>>;
    let kinds: [(&str, Split); 3] = [
        ("points", |s| s.iter().map(|&v| vec![v]).collect()),
        ("line_strip", |s| {
            s.windows(2).map(<[u32]>::to_vec).collect()
        }),
        ("triangle_strip", triangles),
    ];
    for (out, split) in kinds {
        let sh = compile(&STRIPS.replace("OUT", out), spec(","));
        let most = sh.subgroup.prims_in;
        for count in [1, 5, most] {
            let drawn = run(&sh, &list(count, 1, 1)).drawn();
            let want: Vec<Vec<u32>> = (0..count)
                .flat_map(strips)
                .flat_map(|s| split(&s))
                .collect();
            assert_eq!(xs(&drawn), want, "{out} {count}");
            assert!(
                drawn
                    .iter()
                    .flatten()
                    .all(|v| { floats(v.params[0]) == [(v.position[0] as u32 % 100) as f32; 4] })
            );
        }
    }
}

#[test]
fn a_strip_of_known_length_winds_one_way() {
    let sh = compile(
        "layout(points) in;
layout(triangle_strip, max_vertices = 7) out;
void corner(int k) {
    gl_Position = vec4(10 * gl_in[0].gl_Position.x + k);
    EmitVertex();
}
void main() {
    corner(0); corner(1); corner(2); corner(3);
    EndPrimitive();
    corner(4); corner(5); corner(6);
}",
        spec(","),
    );
    let drawn = run(&sh, &list(30, 1, 1)).drawn();
    let strips = (0..30).flat_map(|p| [vec![0, 1, 2, 3], vec![4, 5, 6]].map(|s| (p, s)));
    let want: Vec<Vec<u32>> = strips
        .flat_map(|(p, s)| triangles(&s.iter().map(|k| 10 * p + k).collect::<Vec<_>>()))
        .collect();
    assert_eq!(xs(&drawn), want);
}

#[test]
fn a_shader_that_gives_nothing_asks_for_no_room() {
    let sh = compile(
        "layout(lines) in;
layout(line_strip, max_vertices = 4) out;
void main() { if (gl_in[0].gl_Position.w == 0) { gl_Position = vec4(0); EmitVertex(); } }",
        spec(","),
    );
    let given = run(&sh, &list(20, 2, 2));
    assert_eq!((given.verts.len(), given.prims.len()), (0, 0));
}

#[test]
fn vertices_past_the_most_are_dropped() {
    let sh = compile(
        "layout(points) in;
layout(line_strip, max_vertices = 4) out;
void main() {
    for (int i = 0; i < 6 + gl_PrimitiveIDIn % 3; i++) {
        gl_Position = vec4(10 * gl_in[0].gl_Position.x + i);
        EmitVertex();
    }
}",
        spec(","),
    );
    let drawn = run(&sh, &list(40, 1, 1)).drawn();
    let want: Vec<Vec<u32>> = (0..40)
        .flat_map(|p| (0..3).map(move |i| vec![10 * p + i, 10 * p + i + 1]))
        .collect();
    assert_eq!(xs(&drawn), want);
}

const ADJACENT: &str = "
layout(triangles_adjacency, invocations = 3) in;
layout(line_strip, max_vertices = 6) out;
layout(push_constant) uniform Push { float add; } push;
layout(location = 2) in float beside[6][2];
layout(location = 0) out float sum;
void main() {
    for (int i = 0; i < 6; i += 1 + gl_InvocationID) {
        gl_Position = gl_in[i].gl_Position + vec4(push.add, 0, 0, 0);
        sum = beside[i][gl_InvocationID & 1];
        gl_Layer = gl_PrimitiveIDIn + gl_InvocationID;
        gl_PrimitiveID = 1000 + i;
        EmitVertex();
    }
}";

#[test]
fn each_invocation_reads_every_vertex_of_its_primitive() {
    let asked = Spec {
        primitive_id: true,
        ..Spec::default()
    };
    let sh = compile(ADJACENT, asked);
    let count = sh.subgroup.prims_in;
    let s = Subgroup {
        push: vec![0.5f32.to_bits()],
        ..list(count, 6, 6)
    };
    let drawn = run(&sh, &s).drawn();
    let mut want = Vec::new();
    for p in 0..count {
        for by in 0..3 {
            let picked: Vec<u32> = (0..6).step_by(by as usize + 1).collect();
            let vertex = |&i: &u32| {
                let v = (6 * p + i) as f32;
                let sum = v + [100.0, 200.0][by as usize & 1];
                let sum = [sum, 0.0, 0.0, 0.0].map(f32::to_bits);
                Vertex {
                    position: [v + 0.5, 0.0, 0.0, 1.0],
                    size: None,
                    layer: Some(p + 40 + by),
                    params: vec![sum, [1000 + i, 0, 0, 0]],
                }
            };
            want.extend(
                picked
                    .windows(2)
                    .map(|w| w.iter().map(vertex).collect::<Vec<_>>()),
            );
        }
    }
    assert_eq!(drawn, want);
}

#[test]
fn invocations_that_give_much_have_subgroups_of_their_own() {
    let sh = compile(
        "layout(points, invocations = 32) in;
layout(points, max_vertices = 256) out;
void main() {
    for (int i = 0; i < 256; i++) {
        gl_Position = vec4(1000 * gl_InvocationID + i);
        EmitVertex();
    }
}",
        spec(","),
    );
    let s = Subgroup {
        invocation: 31,
        ..list(1, 1, 1)
    };
    let want: Vec<Vec<u32>> = (31000..31256).map(|x| vec![x]).collect();
    assert_eq!(xs(&run(&sh, &s).drawn()), want);
}

#[test]
fn transform_feedback_takes_the_primitives_in_order_as_far_as_they_fit() {
    let geom = STRIPS
        .replace("OUT", "triangle_strip")
        .replace(
            "layout(location = 0) out vec4 color;",
            "layout(location = 0, xfb_buffer = 1, xfb_offset = 4, xfb_stride = 12) out vec2 color;
layout(xfb_buffer = 0, xfb_stride = 4) out gl_PerVertex {
    layout(xfb_offset = 0) float gl_PointSize;
    vec4 gl_Position;
};",
        )
        .replace(
            "color = vec4(n);",
            "color = gl_Position.xy; gl_PointSize = n;",
        );
    let sh = compile(&geom, spec(","));
    let count = sh.subgroup.prims_in;
    let want: Vec<u32> = (0..count)
        .flat_map(strips)
        .flat_map(|s| triangles(&s).concat())
        .collect();
    for fits in [want.len(), 30, 0] {
        let s = Subgroup {
            xfb: vec![vec![0xff; 4 * want.len()], vec![0xff; 12 * fits + 20]],
            ..list(count, 1, 1)
        };
        let given = run(&sh, &s);
        assert_eq!(xs(&given.drawn()).concat(), want);
        assert_eq!(given.counts, [fits, want.len()].map(|n| n as u32 / 3));
        let [sizes, colors] = [0, 1].map(|b| words(&given.xfb[b]));
        for (k, &x) in want.iter().enumerate() {
            let size = if k < fits {
                ((x % 100) as f32).to_bits()
            } else {
                !0
            };
            assert_eq!(sizes[k], size, "vertex {k}");
            if k < fits {
                assert_eq!(colors[3 * k..3 * k + 3], [!0, (x as f32).to_bits(), 0]);
            }
        }
        assert!(colors[3 * fits..].iter().all(|&w| w == !0));
    }
}

#[test]
fn arrays_of_blocks_and_doubles_are_captured_where_the_interface_says() {
    let vert = "struct S { float a; dvec2 b; float c; };
layout(location = 0, xfb_buffer = 1, xfb_offset = 0, xfb_stride = 32) out Block { S s; } block[2];
void main() {
    for (int i = 0; i < 2; i++) {
        block[i].s = S(gl_VertexIndex, dvec2(i + 1, i + 3), i + 5);
    }
    gl_Position = vec4(0);
}";
    let layout = PipelineLayoutDesc::default();
    let sh = compile_vertex(&stage("vert", vert), "main", &spec(","), &layout).unwrap();
    let s = Subgroup {
        xfb: vec![vec![], vec![0; 96], vec![0; 96]],
        ..list(1, 3, 3)
    };
    let given = run(&sh, &s);
    for (i, buffer) in given.xfb[1..].iter().enumerate() {
        for (v, vertex) in buffer.as_chunks::<32>().0.iter().enumerate() {
            let float = |at| f32::from_le_bytes(*vertex[at..].first_chunk().unwrap());
            let double = |at| f64::from_le_bytes(*vertex[at..].first_chunk().unwrap());
            assert_eq!([float(0), float(24)], [v as f32, i as f32 + 5.0]);
            assert_eq!([double(8), double(16)], [i as f64 + 1.0, i as f64 + 3.0]);
        }
    }
}

#[test]
fn a_vertex_shader_alone_gives_its_primitives_as_they_came() {
    let asked = Spec {
        primitive_id: true,
        ..Spec::default()
    };
    let layout = PipelineLayoutDesc::default();
    let sh = compile_vertex(&stage("vert", VERT), "main", &asked, &layout).unwrap();
    let given = run(&sh, &list(50, 3, 1));
    let want: Vec<Vec<u32>> = (0..50).map(|p| vec![p, p + 1, p + 2]).collect();
    assert_eq!(xs(&given.drawn()), want);
    let ids: Vec<u32> = given.prim_params.iter().map(|p| p[0]).collect();
    assert_eq!(ids, (40..90).collect::<Vec<u32>>());
}

#[test]
fn a_vertex_shader_reads_the_draw_it_is_in() {
    let vert = "
#extension GL_ARB_shader_draw_parameters : require
void main() {
    gl_Position = vec4(gl_BaseVertexARB, gl_BaseInstanceARB, gl_DrawIDARB,
                       gl_InstanceIndex - gl_BaseInstanceARB);
}";
    let layout = PipelineLayoutDesc::default();
    let sh = compile_vertex(&stage("vert", vert), "main", &spec(","), &layout).unwrap();
    let mut s = list(1, 3, 3);
    s.draw = [5, 7, 9];
    s.verts.iter_mut().for_each(|v| v[1] = 2);
    for vertex in run(&sh, &s).verts {
        assert_eq!(vertex.position, [5.0, 7.0, 9.0, 2.0]);
    }
}

#[test]
fn a_vertex_is_given_the_size_its_shader_says() {
    let sizes = |set: &str| {
        let vs = stage(
            "vert",
            &format!("void main() {{ gl_Position = vec4(1); {set} }}"),
        );
        let layout = PipelineLayoutDesc::default();
        let sh = compile_vertex(&vs, "main", &Spec::default(), &layout).unwrap();
        let given = run(&sh, &list(3, 1, 1));
        let sizes: Vec<_> = given.verts.iter().map(|v| v.size).collect();
        (sh.exports_size, sizes)
    };
    assert_eq!(sizes(""), (false, vec![None; 3]));
    let set = "if (gl_VertexIndex != 1) gl_PointSize = 4.0 + gl_VertexIndex;";
    assert_eq!(sizes(set), (true, vec![Some(4.0), Some(1.0), Some(6.0)]));
}
