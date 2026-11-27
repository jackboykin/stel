"""Minimal reproductions of each failure class, for the findings file.

python3 -I reduce.py <out dir>
"""

import os, subprocess, sys

GLSLANG = "glslangValidator"
out = sys.argv[1]
os.makedirs(f"{out}/src", exist_ok=True)
os.makedirs(f"{out}/spv", exist_ok=True)
HEAD = """#version 450
layout(local_size_x = 64) in;
layout(set = 0, binding = 0) readonly buffer IA { uint ia[]; };
layout(set = 0, binding = 1) readonly buffer FA { float fa[]; };
layout(set = 0, binding = 2) buffer OU { uint ou[]; };
layout(set = 0, binding = 3) buffer OF { float of[]; };
layout(push_constant) uniform P { uint pu0; uint pu1; } p;
void main() {
  uint i = gl_GlobalInvocationID.x;
"""
R = {
    "loop_div": "uint r = 0u; for (uint k = 0u; k < (ia[i] & 3u); k++) r++; ou[i] = r;",
    "loop_div_const": "for (uint k = 0u; k < (ia[i] & 3u); k++) {} ou[i] = 7u;",
    "while_div": "uint k = 0u; while (k < (ia[i] & 3u)) k++; ou[i] = k;",
    "loop_div_ifbreak": "uint k = 0u; for (;;) { if (k >= (ia[i] & 3u)) break; k++; } ou[i] = k;",
    "branch_uni_addr": "if (p.pu1 == 13u) ou[i] = 1u; else ou[i] = 2u;",
    "branch_uni_ret": "if (p.pu1 == 13u) { ou[i] = 1u; return; } ou[i] = 2u;",
    "branch_div_ret": "if ((ia[i] & 1u) != 0u) { ou[i] = 1u; return; } ou[i] = 2u;",
    "udiv_1": "ou[i] = ia[i] / 1u;",
    "udiv_small": "ou[i] = ia[i] / ((ia[i + 4096u] & 15u) + 1u);",
    "umod_small": "ou[i] = ia[i] % ((ia[i + 4096u] & 15u) + 1u);",
    "udiv_uni": "ou[i] = ia[i] / p.pu1;",
    "fmul_zero": "of[i] = fa[i] * 0.0;",
    "fmul_zero_inf": "of[i] = (fa[i] * 1e30 * 1e30) * 0.0;",
    "sin": "of[i] = sin(fa[i]);",
    "cos": "of[i] = cos(fa[i]);",
}
for n, b in R.items():
    comp, spv = f"{out}/src/r_{n}.comp", f"{out}/spv/r_{n}.spv"
    open(comp, "w").write(HEAD + "  " + b + "\n}\n")
    open(f"{out}/spv/r_{n}.case", "w").write("groups 1\npush 0x9e3779b9 13\n")
    r = subprocess.run(
        [GLSLANG, "-V", "--target-env", "vulkan1.2", "-o", spv, comp],
        capture_output=True,
        text=True,
    )
    if r.returncode:
        print("glslang", n, r.stdout[-300:])
print(len(R), "reductions")
