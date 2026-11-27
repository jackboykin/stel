#!/usr/bin/env python3
"""Fail if any function in the kernel module objects exceeds the stack budget."""
import re
import subprocess
import sys

BUDGET_BYTES = int(sys.argv[1]) if len(sys.argv) > 1 else 1536
OBJECTS = sys.argv[2:] or ["hosts/linux/host.o", "hosts/linux/glue.o"]

over = []
top = []

for obj in OBJECTS:
    out = subprocess.check_output(["objdump", "-d", "--no-show-raw-insn", obj], text=True)
    fn = ""
    frames = {}
    for line in out.splitlines():
        m = re.match(r"^[0-9a-f]+ <(.+)>:", line)
        if m:
            fn = m.group(1)
            continue
        m = re.search(r"subq?\s+\$(0x[0-9a-f]+),\s*%rsp", line)
        if m:
            sz = int(m.group(1), 16)
            if sz > frames.get(fn, 0):
                frames[fn] = sz
    for name, sz in frames.items():
        top.append((sz, obj, name))
        if sz > BUDGET_BYTES:
            over.append((sz, obj, name))

top.sort(reverse=True)
print(f"stack check (budget {BUDGET_BYTES} B): largest frames:")
for sz, obj, name in top[:10]:
    print(f"  {sz:6d} B  {obj}: {name}")

if over:
    print(f"\nFAIL: {len(over)} function(s) exceed {BUDGET_BYTES} B stack budget:", file=sys.stderr)
    for sz, obj, name in sorted(over, reverse=True):
        print(f"  {sz:6d} B  {obj}: {name}", file=sys.stderr)
    sys.exit(1)
