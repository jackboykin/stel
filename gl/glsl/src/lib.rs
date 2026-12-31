//! OpenGL ES's shading language, versions 1.00 and 3.00, as SPIR-V.

mod budget;
mod builtin;
mod emit;
mod fold;
mod lex;
mod link;
mod parse;
mod tree;
mod ty;

pub use link::{Attribute, Home, Linked, Read, Uniform, UniformBlock, link};
pub use tree::Unit;
pub use ty::{Dim, Num, Sampler, Struct, Type};

pub struct Limits {
    pub attributes: u32,
    pub uniform_vectors: u32,
    pub varyings: u32,
    pub units: u32,
    pub combined_units: u32,
    pub draw_buffers: u32,
    pub blocks: u32,
    pub block_bytes: u32,
}

pub const LIMITS: Limits = Limits {
    attributes: 16,
    uniform_vectors: 1024,
    varyings: 16,
    units: 16,
    combined_units: 32,
    draw_buffers: 8,
    blocks: 12,
    block_bytes: 65536,
};

const EXTENSIONS: &[&str] = &[
    "GL_OES_standard_derivatives",
    "GL_OES_EGL_image_external",
    "GL_OES_EGL_image_external_essl3",
];

pub fn compile(source: &str, vertex: bool) -> Result<Unit, String> {
    let said = |(line, why)| format!("ERROR: 0:{line}: {why}\n");
    let text = lex::lex(source).map_err(said)?;
    parse::parse(text, vertex).map_err(said)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use stel_compiler::{Spec, compile_pixel, compile_vertex};

    use super::*;

    const V: &str = "#version 300 es\nin vec4 a; void main() { gl_Position = a; }";
    const F: &str =
        "#version 300 es\nprecision highp float; out vec4 c; void main() { c = vec4(1); }";

    fn through(v: &str, f: &str) -> Linked {
        let unit = |s: &str, vertex| compile(s, vertex).unwrap_or_else(|log| panic!("{log}\n{s}"));
        let l = link(&unit(v, true), &unit(f, false), &HashMap::new());
        let l = l.unwrap_or_else(|why| panic!("{why}\n{v}\n{f}"));
        let (spec, layout) = (Spec::default(), &l.layout);
        if let Err(e) = compile_vertex(&l.vertex, "main", &spec, layout) {
            panic!("vertex: {e}\n{v}");
        }
        if let Err(e) = compile_pixel(&l.fragment, "main", &spec, layout) {
            panic!("fragment: {e}\n{f}");
        }
        l
    }

    fn body(b: &str) {
        let f = format!(
            "#version 300 es\nprecision highp float; precision highp int;\n\
             uniform float u; uniform int n; uniform vec4 w; uniform mat3 m; uniform bvec2 t;\n\
             uniform sampler2D s; out vec4 c;\n{b}"
        );
        through(V, &f);
    }

    #[test]
    fn the_least_a_program_can_be_runs() {
        let l = through(V, F);
        assert_eq!((l.attributes.len(), l.uniforms.len(), l.bytes), (1, 0, 0));
        through(
            "attribute vec4 p; varying vec2 v; void main() { v = p.xy; gl_Position = p; }",
            "precision mediump float; varying vec2 v; uniform sampler2D s;\n\
             void main() { gl_FragColor = texture2D(s, v) * 2.0; }",
        );
    }

    #[test]
    fn every_statement_value_and_built_in_reaches_the_card() {
        for b in [
            "void main() { vec4 x = w; for (int i = 0; i < n; i++) { if (x.x > 4.0) break; x += w; } c = x; }",
            "void main() { int i = 0; do { i += 2; if (i == 3) continue; } while (i < n); c = vec4(i); }",
            "void main() { switch (n) { case 0: c = w; break; case 1: case 2: c = -w; default: c.x = 1.0; } }",
            "float f(float x) { if (x > 1.0) return 1.0; return x; } void main() { c = vec4(f(u)); }",
            "void g(in float a, inout float b, out float d) { b += a; d = b; a = 0.0; }\n\
             void main() { vec3 x = w.xyz; float y; g(u, x.y, y); c = vec4(x, y); }",
            "void main() { if (u > 0.5) discard; c = w; }",
            "bool f() { return n > 3; } void main() { c = u > 0.0 && f() || t.x ? w : w.wzyx; }",
            "void main() { while (true) { if (n > 2) { c = w; return; } break; } c = vec4(0); }",
            "struct S { float a; vec3 b[2]; mat2 m; }; void main() { S s = S(u, vec3[2](w.xyz, w.yzw), mat2(u)); s.b[n].y = 2.0; c = vec4(s.b[1], s.m[1][1]); }",
            "void main() { vec4 v = vec4(1, true, 3u, u); v.zx = v.xy; v.w++; v[n] -= 1.0; c = v; }",
            "void main() { mat4 a = mat4(m); a[1].xy *= 2.0; c = a * w + w * a; c += transpose(a)[2]; }",
            "void main() { ivec3 i = ivec3(w.xyz); i <<= 2; i ^= ivec3(5); i %= 7; c = vec4(i, ~n); }",
            "const float k[3] = float[](1.0, 2.0, 4.0); void main() { c = vec4(k[n], k.length(), k[1], 0); }",
            "void main() { mat2x3 a = mat2x3(w.xyz, w.wzy); c = vec4(a * w.xy, a == mat2x3(1) ? 1.0 : 0.0); }",
            "void main() { c = vec4(w.xy == w.zw, lessThan(w.xy, w.zw), true); }",
            "const ivec2 k = max(ivec2(1, 5), 3); const uint p = packHalf2x16(vec2(1.0, -2.0));\n\
             const mat2 q = inverse(transpose(mat2(1, 2, 3, 4))); float z[p == 0xc0003c00u ? k.y : 0];\n\
             float o[q[1][0] == 1.0 && q[0][0] == -2.0 ? min(k.x, 4) : 0];\n\
             void main() { c = vec4(z[4], o[2], refract(vec2(1), vec2(1), 0.5)); }",
            "void main() { uvec2 a = uvec2(w.xy); a /= 3u; c = vec4(uintBitsToFloat(a), intBitsToFloat(n), 0); }",
        ] {
            body(b);
        }
        for e in [
            "vec4(sin(w.x), atan(w.y, w.x), pow(abs(w.z), 2.2), exp2(u))",
            "mix(w, w.yxwz, 0.5) + clamp(w, 0.0, 1.0) + smoothstep(0.0, 1.0, w) + step(0.5, w)",
            "mix(w, w.yxwz, lessThan(w, vec4(u)))",
            "vec4(normalize(w.xyz), dot(w, w)) + vec4(cross(w.xyz, w.zyx), length(w))",
            "vec4(reflect(w.xy, w.zw), refract(w.xy, w.zw, 0.7)) + vec4(faceforward(w, w, w))",
            "vec4(determinant(m), inverse(m)[1]) + vec4(matrixCompMult(m, m)[0], 0)",
            "texture(s, w.xy) + textureProj(s, w) + textureLod(s, w.xy, 1.0) + texture(s, w.xy, 0.5)",
            "textureOffset(s, w.xy, ivec2(1, -2)) + texelFetch(s, ivec2(n), 0) + vec4(textureSize(s, 0), 0, 0)",
            "textureGrad(s, w.xy, dFdx(w.xy), dFdy(w.xy)) + fwidth(w)",
            "texture2D(s, w.xy) + texture2DProj(s, w) + texture2D(s, w.xy, fwidth(7.7))",
            "vec4(unpackHalf2x16(packUnorm2x16(w.xy)), unpackSnorm2x16(packHalf2x16(w.zw)))",
            "vec4(isnan(u), isinf(u), any(t), all(not(t))) + mod(w, 3.0) + roundEven(w) + vec4(min(n, 3))",
            "vec4(gl_FragCoord.xy, gl_PointCoord) + vec4(gl_FrontFacing) + vec4(gl_DepthRange.diff)",
        ] {
            body(&format!("void main() {{ c = {e}; }}"));
        }
    }

    #[test]
    fn an_external_sampler_is_two_planes_and_their_colours() {
        const ASKS: &str = "#extension GL_OES_EGL_image_external";
        const ONES: &str = "precision highp float; uniform float u;\n\
            uniform samplerExternalOES e; uniform sampler2D s;";
        let old = format!(
            "{ASKS} : require\n{ONES}\n\
             vec4 at(samplerExternalOES x, vec2 p) {{ return texture2D(x, p); }}\n\
             void main() {{ gl_FragColor = at(e, vec2(u)) + texture2D(e, vec2(0));\n\
             gl_FragColor += texture2D(s, vec2(u)); }}"
        );
        let new = format!(
            "#version 300 es\n{ASKS}_essl3 : require\n{ONES}\n\
             out vec4 c; void main() {{ ivec2 n = textureSize(e, 0);\n\
             c = texture(e, vec2(u) / vec2(n)) + textureProj(e, vec3(u));\n\
             c += texelFetch(e, n - 1, 0) + texture(s, vec2(u)); }}"
        );
        const OLD_V: &str = "attribute vec4 a; void main() { gl_Position = a; }";
        for (v, f) in [(OLD_V, old), (V, new)] {
            let l = through(v, &f);
            let read: Vec<_> = l.units.iter().map(|u| (u.sampler.dim, u.colours)).collect();
            assert_eq!(read, [(Dim::External, Some(16)), (Dim::D2, None)]);
            assert_eq!((l.bytes, l.uniforms.len()), (64, 3));
            let counts: Vec<_> = l.layout.sets[0].bindings.iter().map(|b| b.count).collect();
            assert_eq!(counts, [1, 2, 1]);
        }
    }

    #[test]
    fn uniforms_and_blocks_lie_where_std140_puts_them() {
        let l = through(
            "#version 300 es\nuniform B { mat3 a; float x; bool y; vec2 z[2]; } b; in vec4 p;\n\
             uniform vec3 q; uniform float r[3]; uniform mat2 k; flat out int i;\n\
             void main() { i = b.y ? 1 : 0; gl_Position = vec4(b.a * q, r[2] + b.x) + vec4(k[1], b.z[1]) + p; }",
            "#version 300 es\nprecision highp float; flat in int i; uniform float r[3];\n\
             struct T { vec2 a; float b; }; uniform T t[2]; layout(location = 1) out vec4 c;\n\
             void main() { c = vec4(t[i].a, t[1].b, r[0]); }",
        );
        let of = |name: &str| {
            let u = l.uniforms.iter().find(|u| u.name == name).expect("active");
            match u.home {
                Home::Block { at, stride, .. } => [at, stride, u.count],
                Home::Sampler(_) => panic!("{name} is no sampler"),
            }
        };
        assert_eq!(
            ["q", "r[0]", "k"].map(of),
            [[0, 0, 1], [16, 16, 3], [64, 0, 1]]
        );
        assert_eq!(["t[1].a", "t[1].b"].map(of), [[112, 0, 1], [120, 0, 1]]);
        assert_eq!(l.blocks[0].bytes, 96);
    }

    #[test]
    fn what_a_shader_cannot_say_is_an_error() {
        for bad in [
            "void main() { c = 1.0; }",
            "void main() { c = vec4(1) + 1; }",
            "void main() { w.x = 1.0; }",
            "void main() { float a; float a; }",
            "void main() { c.xx = vec2(1); }",
            "void main() { c = vec4(w[4]); }",
            "void main() { break; }",
            "void main() { undeclared = 1; }",
            "float f() { return 1; } void main() {}",
            "const float a = u; void main() {}",
            "int f(int x) { return x; } void main() { f(1.0); }",
            "struct S { int a; }; void main() { S s; s.b = 1; }",
            "void main() { if (1) c = w; }",
            "float f(const float x) { x = 1.0; return x; } void main() {}",
            "uniform B { float a; float a; } b; void main() {}",
            "uniform sampler2D s; void main() { c = textureOffset(s, w.xy, ivec2(u)); }",
            "vec02 a; void main() {}",
        ] {
            let f = format!(
                "#version 300 es\nprecision highp float; uniform float u; uniform vec4 w; out vec4 c;\n{bad}"
            );
            assert!(compile(&f, false).is_err(), "{bad}");
        }
        for bad in [
            "void main() { float a = 1.0; }",
            "void main() { gl_FragColor = vec4(1); gl_FragData[0] = vec4(1); }",
        ] {
            assert!(compile(bad, false).is_err(), "{bad}");
        }
        let of = |s: &str, vertex| compile(s, vertex).expect("compiles");
        let v = of(
            "#version 300 es\nout vec3 x; void main() { x = vec3(0); }",
            true,
        );
        let f = of(
            "#version 300 es\nprecision highp float; in vec2 x; out vec4 c; void main() { c = x.xyxy; }",
            false,
        );
        assert!(link(&v, &f, &HashMap::new()).is_err());
    }

    #[test]
    fn no_source_takes_more_than_it_may() {
        const MANY: usize = 40_000;
        let around = |a: &str, b: &str| format!("{}1{}", a.repeat(MANY), b.repeat(MANY));
        let main = |s: String| format!("void main() {{ {s} }}");
        let doubled = |first: &str, each: fn(usize) -> String, last: &str| {
            format!("{first}{}{last}", (1..40).map(each).collect::<String>())
        };
        let eight = |i: usize| {
            let j = i - 1;
            format!("struct S{i} {{ S{j} a, b; }}; const S{i} k{i} = S{i}(k{j}, k{j});\n")
        };
        let began = std::time::Instant::now();
        for (what, bad) in [
            ("brackets", main(around("(", ")") + ";")),
            ("signs", main(around("- ", "") + ";")),
            ("blocks", main(around("{", ";}"))),
            ("ifs", main("if (true) ; else ".repeat(MANY) + ";")),
            (
                "a sum",
                main("int u; ".to_owned() + &around("u + ", "") + ";"),
            ),
            (
                "indices",
                main("int a[4]; ".to_owned() + &around("a[", "]") + ";"),
            ),
            (
                "a condition",
                format!(
                    "\n#if {}\n#endif\n{}",
                    around("(", ")"),
                    main(String::new())
                ),
            ),
            (
                "macros",
                doubled(
                    "\n#define A0 1\n",
                    |i| format!("#define A{i} A{0} A{0}\n", i - 1),
                    &format!("A39\n{}", main(String::new())),
                ),
            ),
            (
                "empty macros",
                doubled(
                    "\n#define A0\n",
                    |i| format!("#define A{i} A{0} A{0}\n", i - 1),
                    &format!("A39\n{}", main(String::new())),
                ),
            ),
            (
                "a structure",
                doubled(
                    "struct S0 { float a; }; const S0 k0 = S0(1.0);\n",
                    eight,
                    "",
                ),
            ),
            ("an array", main("float a[16777215];".into())),
            ("arrays", main("{ float a[16384]; } ".repeat(1000))),
            (
                "uniforms",
                format!("uniform float a[16384];{}", main("a[0];".into())),
            ),
            (
                "a block",
                format!("uniform B {{ float a[16384]; }};{}", main(String::new())),
            ),
            (
                "samplers",
                format!(
                    "uniform sampler2D s[16384];{}",
                    main("texture(s[0], vec2(0));".into())
                ),
            ),
            (
                "copies",
                main("float a[16384]; float b[16384]; ".to_owned() + &"a = b;".repeat(MANY)),
            ),
            (
                "labels",
                main(format!(
                    "switch (1) {{ {} ; }}",
                    (0..MANY).map(|i| format!("case {i}:")).collect::<String>()
                )),
            ),
        ] {
            let bad = format!("#version 300 es\nprecision highp float; {bad}");
            let v = compile(V, true).expect("compiles");
            let made = compile(&bad, false).and_then(|f| link(&v, &f, &HashMap::new()));
            let why = made.err().unwrap_or_default();
            assert!(
                why.contains("too ") || why.contains("more "),
                "{what}: {why:.99}"
            );
        }
        assert!(began.elapsed().as_secs() < 60);
        let far =
            "#version 300 es\nlayout(location = 64) in vec4 a; void main() { gl_Position = a; }";
        let of = |s: &str, vertex| compile(s, vertex).expect("compiles");
        assert!(link(&of(far, true), &of(F, false), &HashMap::new()).is_err());
    }
}
