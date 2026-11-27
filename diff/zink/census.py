"""Every spir-v feature a corpus uses, and whether stel's compiler names it.

The compiler stops at a module's first refusal, so its errors undercount
what is missing. This walks every module's disassembly and counts, per
item, the modules using it: opcodes, capabilities, extensions, execution
modes, decorations, builtins, storage classes, image types, GLSL.std.450
instructions. An item is marked `-` when compiler/src/spirv_defs.rs has no
constant for it (so it is certainly unhandled) and `+` when it has one
(named, which is necessary but not sufficient); kinds the compiler keeps
no constants for (capabilities, extensions, image types) go unmarked.

  python3 -I diff/zink/census.py <spirv-dis> <spirv_defs.rs> <dir of .spv>
"""

import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

dis, defs, corpus = sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3])
named = {m.group(1) for m in re.finditer(r"pub const (\w+):", defs.read_text())}
norm = lambda s: re.sub(r"[^A-Z0-9]", "", s.upper())

PREFIX = {
    "op": "OP",
    "capability": "CAP_",
    "decoration": "DEC_",
    "builtin": "BUILTIN_",
    "storage": "STORAGE_",
    "mode": "EXEC_MODE_",
    "model": "EXEC_MODEL_",
    "glsl": "GLSL_STD_450_",
    "dim": "DIM_",
}
known = {k: {norm(n[len(p) :]) for n in named if n.startswith(p)} for k, p in PREFIX.items()}

uses = Counter()
modules = sorted(corpus.glob("*.spv"))
for spv in modules:
    text = subprocess.run(
        [dis, "--no-header", "--raw-id", str(spv)], capture_output=True, text=True, check=True
    ).stdout
    seen = set()
    for line in text.splitlines():
        t = line.split("=", 1)[-1].split()
        if not t:
            continue
        op, args = t[0], t[1:]
        seen.add(("op", op[2:]))
        if op == "OpCapability":
            seen.add(("capability", args[0]))
        elif op in ("OpExtension",):
            seen.add(("extension", " ".join(args).strip('"')))
        elif op == "OpEntryPoint":
            seen.add(("model", args[0]))
        elif op in ("OpExecutionMode", "OpExecutionModeId"):
            seen.add(("mode", args[1]))
        elif op in ("OpDecorate", "OpMemberDecorate", "OpDecorateId"):
            d = args[2] if op == "OpMemberDecorate" else args[1]
            seen.add(("decoration", d))
            if d == "BuiltIn":
                seen.add(("builtin", args[-1]))
        elif op == "OpVariable":
            seen.add(("storage", args[1]))
        elif op == "OpTypePointer":
            seen.add(("storage", args[0]))
        elif op == "OpTypeImage":
            # sampled type, dim, depth, arrayed, ms, sampled, format
            seen.add(("dim", args[1]))
            seen.add(("image", " ".join(args[1:7])))
        elif op in ("OpTypeInt", "OpTypeFloat"):
            seen.add(("type", f"{op[6:]} {args[0]}"))
        elif op == "OpExtInst":
            seen.add(("glsl", args[2]))
    uses.update(seen)

print(f"{len(modules)} modules")
for kind in [
    "model",
    "capability",
    "extension",
    "mode",
    "op",
    "glsl",
    "decoration",
    "builtin",
    "storage",
    "dim",
    "image",
    "type",
]:
    items = sorted(
        ((n, k[1]) for k, n in uses.items() if k[0] == kind), key=lambda x: (-x[0], x[1])
    )
    print(f"\n## {kind}")
    for n, name in items:
        mark = " " if not known.get(kind) else "+" if norm(name) in known[kind] else "-"
        print(f"{n:5} {mark} {name}")
