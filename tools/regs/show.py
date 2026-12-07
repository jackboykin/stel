#!/usr/bin/env python3
"""Shows registers by the fields the blocks' mask tables name.

    show.py <masks> <read>             every register that is not zero
    show.py <masks> <read> <read>      every register the two differ in
    show.py --state [<header>...] < log
                                       every line of a card's state in a log

<masks> is the block's `*_sh_mask.h` in the pinned linux tree
(`$STEL_LINUX/drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_sh_mask.h`),
<read> a file of regs-read's lines. A field is shown where it is not zero, or
where the two reads differ in it; a register the bar has no place for is not
shown.

With --state, the log is whatever holds the lines the core prints of a card's
state (`core/src/state.rs`): dmesg, stel_state or stel_last_end in debugfs,
stel-vfio's output. Each such line is printed again, and under it each of its
registers that is not zero by its fields, from every mask table among the
headers; a log of packet headers, by each packet's opcode, from the
`PACKET3_` names among them (`drivers/gpu/drm/amd/amdgpu/nvd.h`). Every other
line is passed over. With no headers, those of the blocks the state shows in
the pinned tree the dev shell names `STEL_LINUX`.
"""

import os
import re
import sys

FIELD = re.compile(r"#define\s+(\w+?)__(\w+?)(__SHIFT|_MASK)\s+(0x[0-9a-fA-F]+)")
OPCODE = re.compile(r"#define\s+PACKET3_(\w+)\s+(0x[0-9a-fA-F]+)\s*$")
WORDS = re.compile(r"(\w+)=(?:0x([0-9a-f]+)|\[([0-9a-f ]+)\])")
BLOCKS = ("psp", "smu", "mmhub", "gfxhub", "gc", "mes")
HEADERS = (
    "include/asic_reg/gc/gc_12_0_0_sh_mask.h",
    "include/asic_reg/mmhub/mmhub_4_1_0_sh_mask.h",
    "include/asic_reg/mp/mp_14_0_2_sh_mask.h",
    "amdgpu/nvd.h",
)


def fields(path: str) -> dict[str, list[tuple[str, int, int]]]:
    """Each register's fields as (name, shift, mask), in the table's order."""
    shifts: dict[tuple[str, str], int] = {}
    out: dict[str, list[tuple[str, int, int]]] = {}
    with open(path) as f:
        for line in f:
            m = FIELD.match(line)
            if not m:
                continue
            reg, field, kind, value = m.groups()
            if kind == "__SHIFT":
                shifts[reg, field] = int(value, 16)
            else:
                out.setdefault(reg, []).append((field, shifts[reg, field], int(value, 16)))
    return out


def read(path: str) -> dict[str, int]:
    """Each register regs-read found a place for, by name without its `reg`."""
    out = {}
    with open(path) as f:
        for line in f:
            _base, _offset, name, value = line.split()
            if value != "-":
                out[name.removeprefix("reg")] = int(value, 16)
    return out


def opcodes(paths: list[str]) -> dict[int, str]:
    """Each type-3 packet's name by its opcode: the first a header names."""
    out: dict[int, str] = {}
    for path in paths:
        with open(path) as f:
            for line in f:
                m = OPCODE.match(line)
                if m:
                    out.setdefault(int(m[2], 16), m[1])
    return out


def by_fields(word: int, of: list[tuple[str, int, int]]) -> str:
    return " ".join(f"{n}={(word & m) >> s:#x}" for n, s, m in of if word & m)


def packet(header: int, names: dict[int, str]) -> str:
    """A packet header as its type says: type 3's opcode and count."""
    kind = header >> 30
    if kind != 3:
        return f"type{kind}"
    op = (header >> 8) & 0xFF
    return f"{names.get(op, f'{op:#x}')}({(header >> 16) & 0x3FFF})"


def state(headers: list[str]) -> int:
    table: dict[str, list[tuple[str, int, int]]] = {}
    for path in headers:
        for reg, of in fields(path).items():
            table.setdefault(reg, of)
    names = opcodes(headers)
    for line in sys.stdin:
        at = next((line.find(f"{b} ") for b in BLOCKS if f"{b} " in line), -1)
        found = WORDS.findall(line[at:]) if at >= 0 else []
        if not found:
            continue
        print(line.rstrip())
        for reg, one, many in found:
            words = [int(one, 16)] if one else [int(w, 16) for w in many.split()]
            if reg.endswith("_HEADER_DUMP"):
                print(f"    {reg}: {' '.join(packet(w, names) for w in words)}")
                continue
            for i, word in enumerate(words):
                shown = by_fields(word, table.get(reg, []))
                if shown:
                    pipe = f"[{i}]" if len(words) > 1 else ""
                    print(f"    {reg}{pipe}: {shown}")
    return 0


def main() -> int:
    if len(sys.argv) > 1 and sys.argv[1] == "--state":
        amd = f"{os.environ.get('STEL_LINUX', '')}/drivers/gpu/drm/amd"
        return state(sys.argv[2:] or [f"{amd}/{h}" for h in HEADERS])
    if len(sys.argv) not in (3, 4):
        print(__doc__, file=sys.stderr)
        return 2
    table = fields(sys.argv[1])
    reads = [read(p) for p in sys.argv[2:]]
    for name, first in reads[0].items():
        values = [first] + [r.get(name, 0) for r in reads[1:]]
        if not any(values) or (len(values) == 2 and values[0] == values[1]):
            continue
        parts = []
        for field, shift, mask in table.get(name, []):
            got = [(v & mask) >> shift for v in values]
            if any(got) and (len(got) == 1 or got[0] != got[1]):
                parts.append(f"{field}={'>'.join(f'{g:#x}' for g in got)}")
        print(name, ">".join(f"{v:08x}" for v in values), " ".join(parts))
    return 0


if __name__ == "__main__":
    sys.exit(main())
