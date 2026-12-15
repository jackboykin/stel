"""Count the driver's lines in the suite's logs on stdin, then the suite's
word on each case that did not pass.

Numbers that differ from case to case are made alike, and the number of a
SPIR-V opcode or a GLSL.std.450 instruction is replaced by its name from
mesa's pinned grammar, whose directory is the one argument.
"""

import collections
import json
import pathlib
import re
import sys

spirv = pathlib.Path(sys.argv[1])
grammar = json.loads((spirv / "spirv.core.grammar.json").read_text())
ops = {i["opcode"]: i["opname"] for i in grammar["instructions"]}
glsl = {
    int(n): name
    for name, n in re.findall(
        r"GLSLstd450(\w+)\s*=\s*(\d+)", (spirv / "GLSL.std.450.h").read_text()
    )
}


def named(table):
    return lambda m: m.group(1) + table.get(int(m.group(2)), m.group(2))


def alike(line):
    line = re.sub(r"(GLSL\.std\.450 op )(\d+)", named(glsl), line)
    line = re.sub(r"(opcode |spir-v op |operation )(\d+)", named(ops), line)
    line = re.sub(r"compiler \(\w+\)", "compiler", line)
    line = re.sub(r"0x[0-9a-f]+", "0xN", line)
    line = re.sub(r"\.\.\d+", "..N", line)
    line = re.sub(r"(?<![\w.])\d+(?!\w)", "N", line)
    return line


logs = sys.stdin.read()
said = re.findall(r"\[stel-(?:vk|mock|drm)\].*", logs)
for what, n in collections.Counter(map(alike, said)).most_common():
    print(f"{n:7} {what}")

# A case's name, then the suite's word on it: `Fail (the reason)`.
verdict = re.compile(r"^Test case '(.*)'\.\.\n(?:.*\n)*?  (\w+) \((.*)\)$", re.M)
count, first = collections.Counter(), {}
for case, status, reason in verdict.findall(logs):
    if status not in ("Pass", "NotSupported"):
        why = f"{status}: {alike(reason)}"
        count[why] += 1
        first.setdefault(why, case)
for why, n in count.most_common():
    print(f"{n:7} {why}\n        first in {first[why]}")
