"""Generate the synthetic corpus: one small compute shader per operation,
type, operand source and control shape, each with its `.case`.

python3 -I gen.py <out dir> [--check <stel-diff>]
"""

import os, subprocess, sys

GLSLANG = "glslangValidator"
args = sys.argv[1:]
checker = None
if "--check" in args:
    idx = args.index("--check")
    checker = args[idx + 1]
    del args[idx : idx + 2]
out = args[0]
os.makedirs(f"{out}/src", exist_ok=True)
os.makedirs(f"{out}/spv", exist_ok=True)

HEAD = """#version 450
layout(local_size_x = {wg}) in;
layout(set = 0, binding = 0) readonly buffer IA {{ uint ia[]; }};
layout(set = 0, binding = 1) readonly buffer FA {{ float fa[]; }};
layout(set = 0, binding = 2) buffer OU {{ uint ou[]; }};
layout(set = 0, binding = 3) buffer OF {{ float of[]; }};
layout(push_constant) uniform P {{ uint pu0; uint pu1; int pi0; int pi1; float pf0; float pf1; }} p;
"""
# pu0 pu1 pi0 pi1 pf0=1.5 pf1=-2.25
PUSH = "push 0x9e3779b9 0x0000000d -7 0x7ffffff3 0x3fc00000 0xc0100000"
cases = {}


def shader(name, body, wg=64, groups=4, extra="", case=""):
    src = HEAD.format(wg=wg)
    if extra.startswith("layout(local_size"):
        src = src.replace(f"layout(local_size_x = {wg}) in;\n", "")
    src += extra + "void main() {\n  uint i = gl_GlobalInvocationID.x;\n" + body + "\n}\n"
    cases[name] = (src, f"groups {groups}\n{PUSH}\n{case}")


U = {"v": ("ia[i]", "ia[i + 4096u]"), "s": ("p.pu0", "p.pu1"), "k": ("ia[i]", None)}
I = {"v": ("int(ia[i])", "int(ia[i + 4096u])"), "s": ("p.pi0", "p.pi1"), "k": ("int(ia[i])", None)}
F = {"v": ("fa[i]", "fa[i + 4096u]"), "s": ("p.pf0", "p.pf1"), "k": ("fa[i]", None)}
UK = ["0u", "1u", "2u", "7u", "31u", "64u", "0x80000000u", "0xffffffffu", "0x12345678u"]
IK = ["0", "1", "-1", "2", "-16", "65", "0x7fffffff", "-2147483648"]
FK = ["0.0", "1.0", "-1.0", "0.5", "3.0", "1e10", "-0.375"]


def ops(ty, srcs, konst, binops, out):
    for opname, expr in binops.items():
        for mode, (a, b) in srcs.items():
            bs = [b] if b else konst
            for n, bb in enumerate(bs):
                tag = f"{ty}_{opname}_{mode}" + (f"{n}" if mode == "k" else "")
                if mode == "s":
                    body = f"  {out} = {expr.format(a=a, b=bb)};"
                    body = (
                        body.replace(" = ", " = (", 1).rstrip(";")
                        + ")"
                        + (" ^ i;" if out.startswith("ou") else " + float(i);")
                    )
                else:
                    body = f"  {out} = {expr.format(a=a, b=bb)};"
                shader(tag, body)


ub = {
    "add": "{a} + {b}",
    "sub": "{a} - {b}",
    "mul": "{a} * {b}",
    "div": "{a} / ({b} | 1u)",
    "mod": "{a} % ({b} | 1u)",
    "and": "{a} & {b}",
    "or": "{a} | {b}",
    "xor": "{a} ^ {b}",
    "shl": "{a} << ({b} & 31u)",
    "shr": "{a} >> ({b} & 31u)",
    "min": "min({a}, {b})",
    "max": "max({a}, {b})",
    "lt": "uint({a} < {b})",
    "le": "uint({a} <= {b})",
    "eq": "uint({a} == {b})",
    "ne": "uint({a} != {b})",
    "gt": "uint({a} > {b})",
    "ge": "uint({a} >= {b})",
    "mulhi": "umulExtended_hi({a}, {b})",
    "addc": "uaddCarry_c({a}, {b})",
    "sel": "({a} > {b}) ? {a} : ({b} ^ 5u)",
}
ib = {
    "add": "uint({a} + {b})",
    "sub": "uint({a} - {b})",
    "mul": "uint({a} * {b})",
    "div": "uint({a} / (({b} & 0xffff) | 1))",
    "mod": "uint({a} % (({b} & 0xffff) | 1))",
    "shr": "uint({a} >> ({b} & 31))",
    "min": "uint(min({a}, {b}))",
    "max": "uint(max({a}, {b}))",
    "lt": "uint({a} < {b})",
    "le": "uint({a} <= {b})",
    "gt": "uint({a} > {b})",
    "ge": "uint({a} >= {b})",
    "abs": "uint(abs({a}) + {b})",
    "sign": "uint(sign({a}) * 3 + {b})",
    "neg": "uint(-{a} ^ {b})",
    "clamp": "uint(clamp({a}, -1000, {b}))",
    "mulhi": "imulExtended_hi({a}, {b})",
}
fb = {
    "add": "{a} + {b}",
    "sub": "{a} - {b}",
    "mul": "{a} * {b}",
    "div": "{a} / {b}",
    "min": "min({a}, {b})",
    "max": "max({a}, {b})",
    "fma": "fma({a}, {b}, 0.25)",
    "muladd": "{a} * {b} + 0.125",
    "mix": "mix({a}, {b}, 0.25)",
    "step": "step({a}, {b})",
    "mod": "mod({a}, {b} + 4.0)",
    "pow": "pow(abs({a}) + 0.5, {b})",
    "atan2": "atan({a}, {b})",
    "clamp": "clamp({a}, -0.5, {b})",
    "dist": "distance({a}, {b})",
    "neg": "-{a} * {b}",
}
fcmp = {
    "lt": "uint({a} < {b})",
    "le": "uint({a} <= {b})",
    "eq": "uint({a} == {b})",
    "ne": "uint({a} != {b})",
    "gt": "uint({a} > {b})",
    "ge": "uint({a} >= {b})",
    "nan": "uint(isnan({a} / {b}))",
    "inf": "uint(isinf({a} / ({b} * 0.0)))",
}

ops("u32", U, UK, ub, "ou[i]")
ops("i32", I, IK, ib, "ou[i]")
ops("f32", F, FK, fb, "of[i]")
ops("f32cmp", F, FK, fcmp, "ou[i]")

GLSL_HELPERS = """
uint umulExtended_hi(uint a, uint b) { uint h, l; umulExtended(a, b, h, l); return h; }
uint imulExtended_hi(int a, int b) { int h, l; imulExtended(a, b, h, l); return uint(h); }
uint uaddCarry_c(uint a, uint b) { uint c; uint s = uaddCarry(a, b, c); return c ^ s; }
"""
for k, (src, c) in list(cases.items()):
    if "Extended_hi" in src or "uaddCarry_c" in src:
        cases[k] = (src.replace("void main()", GLSL_HELPERS + "void main()"), c)

fun = [
    "abs",
    "sign",
    "floor",
    "ceil",
    "fract",
    "round",
    "roundEven",
    "trunc",
    "sqrt",
    "inversesqrt",
    "exp",
    "exp2",
    "log",
    "log2",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "sinh",
    "tanh",
    "radians",
    "degrees",
]
for f in fun:
    shader(f"f32_{f}_v", f"  of[i] = {f}(fa[i] * 1.75);")
    shader(f"f32_{f}_s", f"  of[i] = {f}(p.pf0 * 1.75) + float(i);")
iun = {
    "bitcount": "uint(bitCount({a}))",
    "findlsb": "uint(findLSB({a}))",
    "findmsb": "uint(findMSB({a}))",
    "findmsbi": "uint(findMSB(int({a})))",
    "reverse": "bitfieldReverse({a})",
    "not": "~{a}",
    "bfe": "bitfieldExtract({a}, 5, 9)",
    "bfei": "uint(bitfieldExtract(int({a}), 3, 17))",
    "bfi": "bitfieldInsert({a}, 0x5au, 7, 8)",
    "bfed": "bitfieldExtract({a}, int(i & 15u), int(i % 9u))",
    "lsb0": "uint(findLSB({a} & 0xffff0000u))",
}
for n, e in iun.items():
    shader(f"u32_{n}_v", f"  ou[i] = {e.format(a='ia[i]')};")
    shader(f"u32_{n}_s", f"  ou[i] = {e.format(a='p.pu0')} ^ i;")

conv = {
    "u2f": "of[i] = float(ia[i]);",
    "i2f": "of[i] = float(int(ia[i]));",
    "f2u": "ou[i] = uint(abs(fa[i]) * 1000.0);",
    "f2i": "ou[i] = uint(int(fa[i] * 1000.0));",
    "f2i_neg": "ou[i] = uint(int(-abs(fa[i]) * 1000.5));",
    "bits": "ou[i] = floatBitsToUint(fa[i]) ^ uint(floatBitsToInt(-fa[i]));",
    "frombits": "of[i] = uintBitsToFloat((ia[i] & 0x807fffffu) | 0x3f000000u);",
    "packhalf": "ou[i] = packHalf2x16(vec2(fa[i], fa[i + 1u]));",
    "unpackhalf": "vec2 v = unpackHalf2x16(ia[i] & 0x3fff3fffu); of[i] = v.x - v.y;",
    "packunorm": "ou[i] = packUnorm4x8(vec4(fa[i], fa[i+1u], fa[i+2u], fa[i+3u]) * 0.5 + 0.5);",
    "unpacksnorm": "vec4 v = unpackSnorm4x8(ia[i]); of[i] = v.x + v.y * 2.0 + v.z * 4.0 + v.w * 8.0;",
    "bool2u": "ou[i] = uint(ia[i] > 100u) + uint(fa[i] > 0.0) * 2u;",
    "u2f_s": "of[i] = float(p.pu0) + float(p.pi0) + float(i);",
    "f2u_s": "ou[i] = uint(p.pf0 * 1000.0) + uint(int(p.pf1 * 100.0)) + i;",
}
for n, b in conv.items():
    shader(f"conv_{n}", "  " + b)

cf = {
    "if_div": "if ((ia[i] & 1u) != 0u) ou[i] = ia[i] * 3u;",
    "ifelse_div": "if ((ia[i] & 1u) != 0u) ou[i] = ia[i] * 3u; else ou[i] = ia[i] + 7u;",
    "ifelse_val": "uint r; if ((ia[i] & 3u) == 0u) r = 11u; else r = ia[i] >> 4; ou[i] = r;",
    "ifelse_nested": "uint r = 0u; if ((ia[i] & 1u) != 0u) { if ((ia[i] & 2u) != 0u) r = 1u; else r = 2u; } else { if ((ia[i] & 4u) != 0u) r = 3u; else r = 4u; } ou[i] = r;",
    "ifelse_uni": "uint r; if (p.pu1 > 5u) r = i * 2u; else r = i * 3u; ou[i] = r;",
    "ret_div": "if ((ia[i] & 3u) == 1u) return; ou[i] = ia[i] ^ 0xffu;",
    "ret_uni": "if (p.pu1 == 13u) { ou[i] = 77u; return; } ou[i] = 5u;",
    "ret_late": "uint r = ia[i]; for (uint k = 0u; k < 8u; k++) { r = r * 1664525u + 1013904223u; if ((r & 15u) == 0u) { ou[i] = k; return; } } ou[i] = r;",
    "loop_uni": "uint r = 0u; for (uint k = 0u; k < p.pu1; k++) r += ia[i + k]; ou[i] = r;",
    "loop_div": "uint r = 0u; uint n = ia[i] & 15u; for (uint k = 0u; k < n; k++) r = r * 31u + k; ou[i] = r;",
    "loop_break": "uint r = ia[i]; uint k = 0u; for (; k < 64u; k++) { r = (r >> 1) ^ (0xedb88320u & -(r & 1u)); if ((r & 7u) == 0u) break; } ou[i] = r + k;",
    "loop_continue": "uint r = 0u; for (uint k = 0u; k < 32u; k++) { if (((ia[i] >> k) & 1u) == 0u) continue; r += k * k; } ou[i] = r;",
    "loop_nested": "uint r = 0u; for (uint a = 0u; a < (ia[i] & 7u); a++) for (uint b = 0u; b < (ia[i + 1u] & 7u); b++) r += a * 8u + b; ou[i] = r;",
    "loop_nested_break": "uint r = 0u; for (uint a = 0u; a < 8u; a++) { for (uint b = 0u; b < 8u; b++) { if (a * b > (ia[i] & 31u)) break; r += 1u; } if (r > (ia[i] & 63u)) break; } ou[i] = r;",
    "while_div": "uint x = ia[i] | 1u; uint n = 0u; while (x != 1u && n < 200u) { x = (x & 1u) != 0u ? 3u * x + 1u : x >> 1; n++; } ou[i] = n;",
    "dowhile": "uint x = ia[i]; uint n = 0u; do { x >>= 3; n++; } while (x != 0u); ou[i] = n;",
    "loop_float": "float s = 0.0; for (int k = 0; k < 16; k++) s = s * 0.5 + fa[i + uint(k)]; of[i] = s;",
    "switch_div": "uint r; switch (ia[i] & 7u) { case 0u: r = 10u; break; case 1u: r = 20u; break; case 5u: r = 50u; break; default: r = ia[i]; } ou[i] = r;",
    "switch_uni": "uint r; switch (p.pu1) { case 13u: r = i; break; default: r = 0u; } ou[i] = r;",
    "phi_swap": "uint a = ia[i], b = ia[i + 1u]; for (uint k = 0u; k < (ia[i+2u] & 15u); k++) { uint t = a; a = b; b = t + k; } ou[i] = a * 3u + b;",
    "phi_swap3": "uint a = ia[i], b = ia[i+1u], c = ia[i+2u]; for (uint k = 0u; k < 5u; k++) { uint t = a; a = b; b = c; c = t; } ou[i] = a + b * 7u + c * 49u;",
    "uniform_in_div": "uint r = 0u; if ((ia[i] & 1u) != 0u) { for (uint k = 0u; k < p.pu1; k++) r += k * p.pu0; } ou[i] = r;",
    "div_in_loop_ifelse": "uint r = 0u; for (uint k = 0u; k < 16u; k++) { if (((ia[i] >> k) & 1u) != 0u) r += k; else r ^= k << 3; } ou[i] = r;",
    "select_vec": "uvec2 a = uvec2(ia[i], ia[i+1u]); uvec2 b = (ia[i] & 1u) != 0u ? a.yx : a; ou[i] = b.x - b.y;",
    "short_circuit": "uint r = 0u; if ((ia[i] & 1u) != 0u && ia[i + 1u] / ((ia[i] >> 1) | 1u) > 3u) r = 1u; if ((ia[i] & 2u) != 0u || ia[i+2u] > 7u) r += 2u; ou[i] = r;",
}
for n, b in cf.items():
    shader(f"cf_{n}", "  " + b)

mem = {
    "vec2": (
        "layout(set=0, binding=4) buffer V2 { uvec2 v2[]; };",
        "v2[i] = uvec2(ia[i], ia[i] + 1u);",
    ),
    "vec3": ("layout(set=0, binding=4) buffer V3 { uvec3 v3[]; };", "v3[i] = uvec3(ia[i], i, 7u);"),
    "vec4": (
        "layout(set=0, binding=4) buffer V4 { uvec4 v4[]; };",
        "v4[i] = uvec4(ia[i], i, 7u, ia[i+1u]);",
    ),
    "vec4_rw": (
        "layout(set=0, binding=4) buffer V4 { uvec4 v4[]; };",
        "uvec4 t = v4[i ^ 1u]; ou[i] = t.x + t.y * 3u + t.z * 5u + t.w * 7u;",
    ),
    "vec3_read": (
        "layout(set=0, binding=4) readonly buffer V3 { vec3 v3[]; };",
        "vec3 t = v3[i]; of[i] = t.x - t.y * t.z;",
    ),
    "struct": (
        "struct S { uint a; float b; uvec2 c; }; layout(set=0, binding=4) buffer SS { S s[]; };",
        "S t = s[i]; t.a += 1u; t.c = t.c.yx; t.b *= 2.0; s[i] = t;",
    ),
    "struct_odd": (
        "struct S { uint a; uvec3 c; float b; }; layout(set=0, binding=4) buffer SS { S s[]; };",
        "s[i].c.y = ia[i]; s[i].b = fa[i]; ou[i] = s[i ^ 3u].a;",
    ),
    "scatter": ("", "ou[(i * 37u) & 1023u] = i;"),
    "gather": ("", "ou[i] = ia[ia[i] & 4095u];"),
    "offset_odd": ("", "ou[i * 3u + 1u] = ia[i * 5u + 3u];"),
    "unrolled_adjacent": (
        "",
        "ou[i*4u] = ia[i*4u+1u]; ou[i*4u+1u] = ia[i*4u]; ou[i*4u+2u] = ia[i*4u+3u]; ou[i*4u+3u] = ia[i*4u+2u];",
    ),
    "adjacent_misaligned": (
        "",
        "ou[i*4u+1u] = ia[i*4u+1u]; ou[i*4u+2u] = ia[i*4u+2u]; ou[i*4u+3u] = ia[i*4u+3u]; ou[i*4u+4u] = ia[i*4u+4u];",
    ),
    "store_order": ("", "ou[2u*i] = 1u; ou[2u*i] = ia[i]; ou[2u*i + 1u] = 3u;"),
    "load_after_store": ("", "ou[i] = ia[i]; ou[i] = ou[i] * 2u + ou[i ^ 0u];"),
    "big_offset": ("", "ou[i + 16000u] = ia[i + 16000u] + 1u;"),
    "uniform_index": ("", "ou[i] = ia[p.pu1] + ia[p.pu1 + 1u];"),
    "atomic_add": ("", "atomicAdd(ou[i & 7u], ia[i] & 0xffu);"),
    "atomic_ret": ("", "ou[64u + i] = atomicAdd(ou[i & 3u], 1u) & 0u | 1u;"),
    "atomic_minmax": (
        "",
        "atomicMax(ou[0], ia[i]); atomicMin(ou[1], ia[i]); atomicXor(ou[2], ia[i]); atomicOr(ou[3], i);",
    ),
    "ubo": (
        "layout(set=0, binding=5) uniform UB { uvec4 ub[16]; };",
        "ou[i] = ub[i & 15u].x + ub[3].w;",
    ),
    "ssbo_array": (
        "layout(set=1, binding=0) buffer AR { uint w[]; } arr[3];",
        "arr[i % 3u].w[i] = ia[i]; ou[i] = arr[2].w[i + 1u];",
    ),
    "set1": ("layout(set=1, binding=2) buffer T { uint t[]; };", "t[i] = ia[i] * 2u;"),
    "byte_extract": ("", "ou[i] = (ia[i] >> 8) & 0xffu | ((ia[i] >> 24) << 16);"),
}
for n, (extra, b) in mem.items():
    shader(f"mem_{n}", "  " + b, extra=extra)

B = "layout(local_size_x = 8, local_size_y = 4, local_size_z = 2) in;\n"
shader(
    "bi_local3d",
    "  uint l = gl_LocalInvocationIndex + gl_WorkGroupID.x * 64u + gl_WorkGroupID.y * 256u;\n  ou[l] = gl_LocalInvocationID.x | (gl_LocalInvocationID.y << 8) | (gl_LocalInvocationID.z << 16) | (gl_WorkGroupID.y << 24);",
    extra=B,
    case="groups 2 3 1",
)
shader(
    "bi_global3d",
    "  uvec3 g = gl_GlobalInvocationID; ou[g.x + g.y * 16u + g.z * 256u] = g.x * 1000u + g.y * 10u + g.z;",
    extra=B,
    case="groups 2 2 3",
)
shader(
    "bi_numgroups",
    "  i += (gl_WorkGroupID.y + gl_WorkGroupID.z * 2u) * 256u; ou[i] = gl_NumWorkGroups.x * 100u + gl_NumWorkGroups.y * 10u + gl_NumWorkGroups.z + gl_WorkGroupID.z;",
    case="groups 4 2 3",
)
shader("bi_wgsize", "  ou[i] = gl_WorkGroupSize.x + gl_LocalInvocationID.x * 2u;", wg=96)

for wg in (32, 33, 128, 256, 512, 1024):
    shader(
        f"wg_{wg}", "  ou[i] = gl_LocalInvocationID.x * 65536u + gl_WorkGroupID.x;", wg=wg, groups=3
    )
LDS = "shared uint sh[1024];\n"
for wg in (64, 256, 1024):
    shader(
        f"lds_rev_{wg}",
        f"  uint l = gl_LocalInvocationID.x; sh[l] = ia[i]; barrier(); ou[i] = sh[{wg - 1}u - l];",
        wg=wg,
        extra=LDS,
    )
    shader(
        f"lds_reduce_{wg}",
        f"  uint l = gl_LocalInvocationID.x; sh[l] = ia[i] & 0xffffu; barrier();\n  for (uint s = {wg // 2}u; s > 0u; s >>= 1) {{ if (l < s) sh[l] += sh[l + s]; barrier(); }}\n  if (l == 0u) ou[gl_WorkGroupID.x] = sh[0];",
        wg=wg,
        extra=LDS,
    )
shader(
    "lds_atomic",
    "  if (gl_LocalInvocationID.x < 8u) sh[gl_LocalInvocationID.x] = 0u; barrier(); atomicAdd(sh[gl_LocalInvocationID.x & 7u], 1u); barrier(); ou[i] = sh[gl_LocalInvocationID.x & 7u];",
    extra="shared uint sh[8];\n",
    case="",
)
shader(
    "lds_float",
    "  sh2[gl_LocalInvocationID.x] = fa[i] * 2.0; barrier(); of[i] = sh2[gl_LocalInvocationID.x ^ 5u] + sh2[0];",
    extra="shared float sh2[64];\n",
)
shader(
    "lds_vec4",
    "  shv[gl_LocalInvocationID.x] = uvec4(ia[i], i, ia[i+1u], 9u); barrier(); uvec4 t = shv[63u - gl_LocalInvocationID.x]; ou[i] = t.x ^ t.y ^ t.z ^ t.w;",
    extra="shared uvec4 shv[64];\n",
)

for n in (8, 16, 32, 48, 64, 96, 128, 192, 256, 384):
    decl = "\n".join(f"  uint v{k} = ia[i + {k}u] * {2 * k + 1}u;" for k in range(n))
    mix = "\n".join(f"  v{k} ^= v{(k * 7 + 3) % n} >> {k % 31 + 1};" for k in range(n))
    tail = " + ".join(f"v{k} * {k + 1}u" for k in range(n))
    shader(f"rp_{n}", f"{decl}\n{mix}\n  ou[i] = {tail};")
    fdecl = "\n".join(f"  float f{k} = fa[i + {k}u] + {k}.0;" for k in range(n))
    ftail = " + ".join(f"f{k} * f{(k + 1) % n}" for k in range(n))
    shader(f"rpf_{n}", f"{fdecl}\n  of[i] = {ftail};")
    lbody = "\n".join(f"    v{k} = v{k} * 3u + v{(k + 1) % n};" for k in range(n))
    shader(
        f"rpl_{n}",
        f"{decl}\n  for (uint t = 0u; t < (ia[i] & 3u) + 1u; t++) {{\n{lbody}\n  }}\n  ou[i] = {tail};",
    )
    # radv runs out of memory compiling the 384 of this.
    if n in (192, 256):
        rot = (
            f"uint r = v0;"
            + "".join(f" v{k} = v{k + 1};" for k in range(n - 1))
            + f" v{n - 1} = r;"
        )
        shader(
            f"rpn_{n}",
            f"{decl}\n  for (uint t = 0u; t < (ia[i] & 3u) + 1u; t++) {{\n"
            f"    for (uint u = 0u; u < ((ia[i] >> 2) & 3u); u++) {{\n{lbody}\n"
            f"      if ((u ^ i) % 3u == 0u) {{ {rot} }}\n    }}\n    {rot}\n  }}\n  ou[i] = {tail};",
        )

for n in (24, 64, 300):
    shader(
        f"arr_{n}",
        f"  uint a[{n}];\n  for (uint k = 0u; k < {n}u; k++) a[(k + ia[i]) % {n}u] = ia[i + k] + k;\n"
        f"  uint acc = 0u;\n  for (uint k = 0u; k < {n}u; k++) acc = acc * 3u ^ a[(k * 7u + i) % {n}u];\n  ou[i] = acc;",
    )

fails = 0
for name, (src, case) in sorted(cases.items()):
    comp, spv = f"{out}/src/{name}.comp", f"{out}/spv/{name}.spv"
    open(comp, "w").write(src)
    open(f"{out}/spv/{name}.case", "w").write(case)
    r = subprocess.run(
        [GLSLANG, "-V", "--target-env", "vulkan1.2", "-o", spv, comp],
        capture_output=True,
        text=True,
    )
    if r.returncode:
        fails += 1
        print(f"glslang {name}: {r.stdout.strip().splitlines()[-2:]}")
print(f"{len(cases)} shaders, {fails} rejected by glslang")
if checker:
    r = subprocess.run([checker, "check", f"{out}/spv"])
    if r.returncode:
        sys.exit(r.returncode)
