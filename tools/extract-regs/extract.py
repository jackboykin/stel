#!/usr/bin/env python3
"""Extract register offsets, bitfields, firmware constants and layouts,
golden settings and clear-state extents from a pinned Linux amdgpu tree into
plain Rust: what the code asks for by name, from the headers manifest.json
says each module is read from.
"""

import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent.parent))

import cheader
import extracted

INT = r"(0[xX][0-9a-fA-F]+|\d+)"
GOLDEN = re.compile(
    rf"SOC15_REG_GOLDEN_VALUE\s*\(\s*\w+\s*,\s*\d+\s*,\s*(\w+)\s*,\s*{INT}\s*,\s*{INT}\s*\)"
)


def row(offsets, name):
    """Which of a row a register is the first of, as `.row(how many, how far
    apart)`: one the header lists once per instance, `regHUBP0_...` then
    `regHUBP1_...`, each as far on from the last and from one base. Any other
    stands alone."""
    for m in re.finditer(r"0(?=_)", name):
        places = []
        while (nth := f"{name[: m.start()]}{len(places)}{name[m.end() :]}") in offsets:
            places.append((offsets[nth], offsets[f"{nth}_BASE_IDX"]))
        steps = {b - a for (a, _), (b, _) in zip(places, places[1:])}
        if len(steps) == 1 and len({base for _, base in places}) == 1:
            return f".row({len(places)}, 0x{steps.pop():04x})"
    return ""


def registers(root, spec, wanted):
    """The registers and fields asked for of a block, a register by the
    hardware id whose bases it counts from, a base's index and a dword offset,
    and a field by its register, which comes with it. Two blocks that are one
    design `strip` what tells their names apart."""

    def said(name):
        return name.removeprefix("reg").removeprefix(spec.get("strip", "")).upper()

    offsets = cheader.values(root / f"{spec['at']}_offset.h")
    masks = cheader.values(root / f"{spec['at']}_sh_mask.h")
    known = {said(n): n for n in offsets if f"{n}_BASE_IDX" in offsets}
    facts, fields = {}, {}
    for name, shift in masks.items():
        field = name.removesuffix("__SHIFT")
        rust = said(field.replace("__", "_"))
        if rust not in wanted or f"{field}_MASK" not in masks:
            continue
        reg, bits = said(field.split("__")[0]), f"{shift}, 0x{masks[f'{field}_MASK']:08x}"
        if reg in known:
            facts[reg] = None
            fields[rust] = ("RegField", f"RegField::extracted({reg}, {bits})")
        else:
            fields[rust] = ("Field", f"Field::extracted({bits})")
    for rust, name in known.items():
        if rust in wanted or rust in facts:
            facts.pop(rust, None)
            facts[rust] = ("Reg", place(spec, offsets, name) + row(offsets, name))
    return facts | fields


def place(spec, offsets, name):
    ids = spec["id"] if isinstance(spec["id"], dict) else {"": spec["id"]}
    of = next(i for prefix, i in ids.items() if name.removeprefix("reg").startswith(prefix))
    return f"Reg::extracted({of}, {offsets[f'{name}_BASE_IDX']}, 0x{offsets[name]:04x})"


def shifts(path):
    """Shifts of one-argument field macros such as `#define F(x) ((x) << 20)`,
    the macro taken at 1, where that is one bit."""
    text = re.sub(r"\\\r?\n", " ", path.read_text())
    facts = {}
    for name, arg, body in re.findall(r"^\s*#\s*define\s+(\w+)\((\w+)\)\s+(.*)$", text, re.M):
        unit = cheader.worth(re.sub(rf"\b{arg}\b", "1", body), {})
        if unit and unit & (unit - 1) == 0:
            facts[f"{name}_SHIFT"] = ("u32", f"{unit.bit_length() - 1}")
    return facts


def array(path, name, row):
    """What `row` finds in each entry of a C array."""
    clean = cheader.bare(path.read_text())
    m = re.search(rf"\b{name}\s*\[\s*\]\s*=\s*\{{(.*?)\}}\s*;", clean, re.S)
    found = m and re.findall(row, m[1])
    if not found:
        raise SystemExit(f"no array {name} in {path}")
    return found


def golden(root, spec, block):
    offsets = cheader.values(root / f"{block['at']}_offset.h")
    return {
        rust: [
            f"GoldenSetting {{ reg: {place(block, offsets, reg)}, "
            f"mask: 0x{int(mask, 0):08x}, value: 0x{int(value, 0):08x} }}"
            for reg, mask, value in array(root / spec["source"], c, GOLDEN)
        ]
        for rust, c in spec["tables"].items()
    }


def extents(root, spec):
    """Clear-state extents, a first register and how many follow: every
    register of one is cleared to 0, or this says so."""
    tables = {}
    for rust, c in spec["tables"].items():
        tables[rust] = []
        for name, first, count in array(
            root / spec["source"], c, rf"\{{\s*([A-Za-z]\w*)\s*,\s*{INT}\s*,\s*{INT}"
        ):
            clear = [int(v, 0) for v in array(root / spec["source"], name, INT)]
            if clear != [0] * int(count, 0):
                raise SystemExit(f"{name} is not {count} zeroes")
            tables[rust].append(f"(0x{int(first, 0):08x}, {int(count, 0)})")
    return tables


def pairs(root, spec):
    return {
        rust: [
            f"(0x{int(a, 0):04x}, 0x{int(b, 0):02x})"
            for a, b in array(root / spec["source"], c, rf"\{{\s*{INT}\s*,\s*{INT}\s*\}}")
        ]
        for rust, c in spec["tables"].items()
    }


SETTING = """
#[derive(Clone, Copy)]
pub struct GoldenSetting {
    pub reg: Reg,
    pub mask: u32,
    pub value: u32,
}"""


def module(root, pin, output, entry):
    wanted = extracted.asked(output)
    read = []

    def header(rel):
        if rel not in read:
            read.append(rel)
        return root / rel

    facts = {}
    block = entry.get("registers")
    if block:
        header(f"{block['at']}_offset.h")
        header(f"{block['at']}_sh_mask.h")
        facts |= registers(root, block, wanted)
    if "shifts" in entry:
        facts |= shifts(header(entry["shifts"]))
    strip = block.get("strip", "") if block else ""
    for rel, ty, *(only, *seeds) in (
        [*c, ""] if len(c) == 2 else c for c in entry.get("consts", [])
    ):
        for name, value in cheader.values(header(rel), *map(header, seeds)).items():
            rust = name.removeprefix("reg").removeprefix(strip).upper()
            if rust in wanted and rust not in facts and rust.startswith(only):
                said = cheader.literal(value, "u32" if ty == "RegAt" else ty)
                facts[rust] = (ty, f"RegAt::extracted({said})" if ty == "RegAt" else said)
    for spec in entry.get("layouts", []):
        header(spec["header"])
        facts |= cheader.layouts(root, spec, wanted)
    lines = extracted.written(output, facts)
    if "golden" in entry:
        header(entry["golden"]["source"])
        lines += [SETTING, *table("GoldenSetting", golden(root, entry["golden"], block))]
    if "cs_extents" in entry:
        header(entry["cs_extents"]["source"])
        lines += table("(u32, u32)", extents(root, entry["cs_extents"]))
    if "c_pairs" in entry:
        header(entry["c_pairs"]["source"])
        lines += table("(u16, u8)", pairs(root, entry["c_pairs"]))
    opening = extracted.head(
        entry["doc"],
        f"Linux {pin['tag']} ({pin['commit']}).",
        "Source headers:",
        *(f"- `{h}`" for h in read),
    )
    return "\n".join(opening + extracted.reached(output, lines) + lines) + "\n"


def table(ty, tables):
    for name, entries in tables.items():
        yield from ("", f"pub const {name}: &[{ty}] = &[", *(f"    {e}," for e in entries), "];")


def generate(root, pin, manifest):
    return {output: module(root, pin, output, entry) for output, entry in manifest.items()}


if __name__ == "__main__":
    sys.exit(extracted.door("--linux", "the pinned Linux tree", __file__, generate))
