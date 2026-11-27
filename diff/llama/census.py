"""Which spir-v features each shader needs, counted over a corpus.

python3 -I census.py <spirv-dis> <spv dir> [compile.txt]
A shader is counted under every feature it uses; with stel's compile log
it also prints, per feature, how many shaders that compile use it.
"""

import os, re, subprocess, sys

dis, d = sys.argv[1], sys.argv[2]
ok = set()
if len(sys.argv) > 3:
    ok = {l.split()[1] for l in open(sys.argv[3]) if l.startswith("ok ")}
FEAT = {
    "switch": r"OpSwitch",
    "function call": r"OpFunctionCall",
    "float16": r"OpTypeFloat 16\b(?! BFloat)",
    "bfloat16": r"OpTypeFloat 16 BFloat16",
    "float8/e2m1": r"OpTypeFloat 8|OpTypeFloat 4",
    "int8": r"OpTypeInt 8 ",
    "int16": r"OpTypeInt 16 ",
    "int64": r"OpTypeInt 64 ",
    "float64": r"OpTypeFloat 64",
    "subgroup ops": r"OpGroupNonUniform",
    "subgroup builtins": r"BuiltIn Subgroup|BuiltIn NumSubgroups",
    "cooperative matrix": r"OpTypeCooperativeMatrix",
    "integer dot": r"OpSDot|OpUDot|OpSUDot",
    "atomics": r"OpAtomic",
    "workgroup memory": r"Workgroup",
    "barrier": r"OpControlBarrier",
    "spec-sized array": None,
    "private array": r"_ptr_Function__arr|OpTypePointer Function %_arr",
    "if/else": r"OpSelectionMerge",
    "loop": r"OpLoopMerge",
    "phi": r"OpPhi",
    "image/sampler": r"OpTypeImage|OpTypeSampler",
    "buffer reference": r"PhysicalStorageBuffer",
    "matrix types": r"OpTypeMatrix",
    "vector shuffle": r"OpVectorShuffle",
    "bitcast": r"OpBitcast",
    "frem/fmod": r"OpFRem|OpFMod",
    "signed div/mod": r"OpSDiv|OpSRem|OpSMod",
}
counts = {k: [0, 0] for k in FEAT}
n = 0
for f in sorted(os.listdir(d)):
    if not f.endswith(".spv"):
        continue
    n += 1
    t = subprocess.run([dis, "--raw-id", os.path.join(d, f)], capture_output=True, text=True).stdout
    spec = set(re.findall(r"(%\d+) = OpSpecConstant", t))
    lens = re.findall(r"OpTypeArray %\d+ (%\d+)", t)
    for k, rx in FEAT.items():
        hit = any(l in spec for l in lens) if rx is None else re.search(rx, t) is not None
        if hit:
            counts[k][0] += 1
            counts[k][1] += f[:-4] in ok
print(f"{n} shaders")
for k, (c, o) in sorted(counts.items(), key=lambda x: -x[1][0]):
    print(f"{c:5d} {k}" + (f"  ({o} of them compile)" if ok else ""))
