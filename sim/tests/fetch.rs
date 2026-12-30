use stel_compiler::{
    PipelineLayoutDesc, SPLIT_ENTRY_DWORDS, Source, Spec, VERTEX_ENTRY_DWORDS, VertexShader,
    compile_geometry, compile_vertex,
};
use stel_core::gc::v12_0_rsrc::{SWIZZLE_0, SWIZZLE_1, Swizzle, vertex_buffer};
use stel_core::gc::v12_0_rsrc_defs as d;
use stel_sim::ngg::{FETCHED_VA, Subgroup};

use super::geometry::{list, run, spec, stage};

struct Attribute {
    format: u32,
    each: (u32, usize),
    swizzle: [Swizzle; 4],
    per_instance: bool,
}

const ATTRIBUTES: [Attribute; 4] = [
    Attribute {
        format: d::GFX11_FORMAT_8_8_8_8_UNORM,
        each: (d::GFX11_FORMAT_8_UNORM, 1),
        swizzle: [2, 1, 0, 3],
        per_instance: false,
    },
    Attribute {
        format: d::GFX11_FORMAT_32_32_FLOAT,
        each: (d::GFX11_FORMAT_32_FLOAT, 4),
        swizzle: [0, 1, SWIZZLE_0, SWIZZLE_1],
        per_instance: false,
    },
    Attribute {
        format: d::GFX11_FORMAT_16_16_SINT,
        each: (d::GFX11_FORMAT_16_SINT, 2),
        swizzle: [0, 1, SWIZZLE_0, SWIZZLE_1],
        per_instance: true,
    },
    Attribute {
        format: d::GFX11_FORMAT_8_8_UINT,
        each: (d::GFX11_FORMAT_8_UINT, 1),
        swizzle: [0, 1, SWIZZLE_0, SWIZZLE_1],
        per_instance: false,
    },
];

const VERT: &str = "
layout(location = 0) in vec3 a;
layout(location = 0, component = 3) in float a_w;
layout(location = 1) in vec2 b;
layout(location = 2) in ivec2 c;
layout(location = 3) in uvec4 e;
layout(location = 0) flat out uvec4 o[4];
void main() {
    gl_Position = vec4(0, 0, 0, 1);
    o[0] = floatBitsToUint(vec4(a, a_w));
    o[1] = uvec4(floatBitsToUint(b), 0, 0);
    o[2] = uvec4(c, 0, 0);
    o[3] = e;
}";

const PASS: &str = "
layout(points) in;
layout(points, max_vertices = 1) out;
layout(location = 0) flat in uvec4 a[][4];
layout(location = 0) flat out uvec4 o[4];
void main() {
    gl_Position = gl_in[0].gl_Position;
    o = a[0];
    EmitVertex();
}";

const VERTICES: u32 = 40;

type Places = [(usize, usize); 4];

fn table(places: &Places, split: u32) -> Vec<u32> {
    let mut table = Vec::new();
    for (location, (a, &(at, stride))) in ATTRIBUTES.iter().zip(places).enumerate() {
        let from = |at: usize, format, swizzle| {
            vertex_buffer(
                FETCHED_VA + at as u64,
                VERTICES,
                stride as u32,
                format,
                swizzle,
            )
        };
        let (format, bytes) = a.each;
        let component = |s: Swizzle| match s {
            SWIZZLE_0 | SWIZZLE_1 => from(at, format, [s; 4]),
            s => from(at + usize::from(s) * bytes, format, [0; 4]),
        };
        if split >> location & 1 != 0 {
            table.extend(a.swizzle.map(component).as_flattened());
        } else {
            table.extend(from(at, a.format, a.swizzle));
            if split != 0 {
                table.extend([0; SPLIT_ENTRY_DWORDS - VERTEX_ENTRY_DWORDS]);
            }
        }
        table.extend([!0, 1, 0, a.per_instance.into()]);
    }
    table
}

fn built(split: u32, regs: &str) -> [VertexShader; 2] {
    let spec = Spec {
        split_inputs: split,
        ..spec(regs)
    };
    let layout = PipelineLayoutDesc::default();
    let (vert, geom) = (stage("vert", VERT), stage("geom", PASS));
    let of = |spirv| Source {
        spirv,
        entry: "main",
        spec,
    };
    [
        compile_vertex(&vert, "main", &spec, &layout).unwrap(),
        compile_geometry(&of(&vert), &of(&geom), &layout).unwrap(),
    ]
}

fn bytes() -> Vec<u8> {
    (0..4096u32)
        .map(|i| (i.wrapping_mul(0x9e37_79b1) >> 23) as u8)
        .collect()
}

fn drawn(places: &Places, split: u32) -> Subgroup {
    let mut s = Subgroup {
        fetched: bytes(),
        vertex_table: table(places, split),
        ..list(VERTICES, 1, 1)
    };
    s.verts.iter_mut().for_each(|v| v[1] = v[0] / 7);
    s
}

fn right(places: &Places, split: u32, regs: &str) {
    let given = built(split, regs).map(|sh| run(&sh, &drawn(places, split)).verts);
    assert_eq!(given[0], given[1]);
    let held = bytes();
    for (v, vertex) in given[0].iter().enumerate() {
        let at = |a: usize, index: usize, byte: usize| {
            u32::from(held[places[a].0 + places[a].1 * index + byte])
        };
        let unorm = |byte| (at(0, v, byte) as f32 / 255.0).to_bits();
        let word = |byte| (0..4usize).fold(0, |w, b| w | at(1, v, byte + b) << (8 * b));
        let short = |byte| (at(2, v / 7, byte) | at(2, v / 7, byte + 1) << 8) as u16 as i16;
        let want = [
            [unorm(2), unorm(1), unorm(0), unorm(3)],
            [word(0), word(4), 0, 0],
            [short(0) as u32, short(2) as u32, 0, 0],
            [at(3, v, 0), at(3, v, 1), 0, 1],
        ];
        assert_eq!(vertex.params, want, "vertex {v}, {split:#x} split");
    }
}

const ALIGNED: Places = [(0, 12), (4, 12), (512, 4), (1024, 2)];

#[test]
fn an_attribute_that_lies_badly_is_fetched_a_component_at_a_time() {
    let badly = [(1, 7), (4, 12), (514, 6), (1025, 3)];
    for regs in [",", "24,"] {
        right(&ALIGNED, 0, regs);
        right(&ALIGNED, 0b1111, regs);
        right(&badly, 0b1101, regs);
    }
}
