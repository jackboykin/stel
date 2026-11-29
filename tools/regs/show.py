#!/usr/bin/env python3
"""Shows what regs-read read, by the fields the block's mask table names.

    show.py <masks> <read>            every register that is not zero
    show.py <masks> <read> <read>     every register the two differ in

<masks> is the block's `*_sh_mask.h` in the pinned linux tree
(`$STEL_LINUX/drivers/gpu/drm/amd/include/asic_reg/dcn/dcn_4_1_0_sh_mask.h`),
<read> a file of regs-read's lines. A field is shown where it is not zero, or
where the two reads differ in it; a register the bar has no place for is not
shown.
"""

import re
import sys

FIELD = re.compile(r"#define\s+(\w+?)__(\w+?)(__SHIFT|_MASK)\s+(0x[0-9a-fA-F]+)")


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


def main() -> int:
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
