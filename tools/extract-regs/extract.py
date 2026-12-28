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


def registers(root, block):
    """A block's registers, a base's index and a dword offset each, and their fields."""
    offsets = cheader.values(root / f"{block}_offset.h")
    masks = cheader.values(root / f"{block}_sh_mask.h")
    facts = {
        name.removeprefix("reg").upper(): (
            "Reg",
            f"Reg::extracted({offsets[f'{name}_BASE_IDX']}, 0x{offset:04x})",
        )
        for name, offset in offsets.items()
        if f"{name}_BASE_IDX" in offsets
    }
    for name, shift in masks.items():
        field = name.removesuffix("__SHIFT")
        if f"{field}_MASK" in masks:
            facts[field.replace("__", "_").upper()] = (
                "Field",
                f"Field::extracted({shift}, 0x{masks[f'{field}_MASK']:08x})",
            )
    return facts


def rows(root, block, odd, wanted):
    """Registers the header lists once per instance, `regHUBP0_...` then
    `regHUBP1_...`: how many instances it has, and how far apart they lie,
    refused unless every register asked for of every instance lies that far on
    from the last. A row is named by what comes before its number, and `odd`
    says which registers are another row's, `#` the number in their names."""
    offsets = cheader.values(root / f"{block}_offset.h")
    firsts = {n.removeprefix("reg"): n for n in offsets if f"{n}_BASE_IDX" in offsets}
    asked = [n for n in firsts if n.upper() in wanted]
    taken = {
        row: [n for n in asked if re.fullmatch(p.replace("#", "0"), n)] for row, p in odd.items()
    }
    facts = {}
    for row in dict.fromkeys(re.findall(r"(\w+)_INSTANCE(?:S|_DWORDS)\b", " ".join(wanted))):
        number = odd.get(row, f"{row}#").split("#")[0]
        own = taken.get(row) or [
            n
            for n in asked
            if n.startswith(f"{row}0_") and not any(n in others for others in taken.values())
        ]
        if not own:
            raise SystemExit(f"{row}: the code asks for none of its registers")

        def nth(name, i):
            if row in odd:
                return "reg" + re.sub(rf"^({number})0_", rf"\g<1>{i}_", name)
            return f"reg{row}{i}{name[len(row) + 1 :]}"

        count = 1
        while all(nth(n, count) in offsets for n in own):
            count += 1
        if count < 2 or any(nth(n, count) in offsets for n in own):
            raise SystemExit(f"{row}: its registers do not run to the same instance")
        distance = offsets[nth(own[0], 1)] - offsets[nth(own[0], 0)]
        for name in own:
            for i in range(count):
                if offsets[nth(name, i)] != offsets[nth(name, 0)] + i * distance:
                    raise SystemExit(f"{nth(name, i)} is not {i} instances of {distance:#x} on")
                if offsets[f"{nth(name, i)}_BASE_IDX"] != offsets[f"{nth(name, 0)}_BASE_IDX"]:
                    raise SystemExit(f"{nth(name, i)} has another base")
        facts[f"{row}_INSTANCES"] = ("u8", f"{count}")
        facts[f"{row}_INSTANCE_DWORDS"] = ("u32", f"0x{distance:04x}")
    return facts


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
    offsets = cheader.values(root / f"{block}_offset.h")
    return {
        rust: [
            f"GoldenSetting {{ reg: Reg::extracted({offsets[f'{reg}_BASE_IDX']}, 0x{offsets[reg]:04x}), "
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
        header(f"{block}_offset.h")
        header(f"{block}_sh_mask.h")
        facts |= registers(root, block) | rows(root, block, entry.get("rows", {}), wanted)
    if "shifts" in entry:
        facts |= shifts(header(entry["shifts"]))
    for rel, ty, *(only, *seeds) in (
        [*c, ""] if len(c) == 2 else c for c in entry.get("consts", [])
    ):
        for name, value in cheader.values(header(rel), *map(header, seeds)).items():
            rust = name.removeprefix("reg").upper()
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
