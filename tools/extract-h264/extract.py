#!/usr/bin/env python3
"""Extract the tables of the pinned H.264 specification into plain Rust.

The specification text comes from `pdftotext -layout`, page headers and footers
stripped. A table is read by a function named for it, which also proves of the
rows it read what the table's own shape promises: a table read wrong fails
here, not in a decoder.
"""

import argparse
import pathlib
import re
import subprocess
import sys
import tomllib

OUTPUT = "codec/src/h264/tables_defs.rs"
FOOTER = re.compile(r"^\s*(\d+\s+)?Rec\. ITU-T H\.264 \(V\d+\) \(\d+/\d+\)(\s+[ivxlc\d]+)?\s*$")


def body(spec_pdf):
    """The lines of the specification, page furniture dropped."""
    proc = subprocess.run(
        ["pdftotext", "-layout", str(spec_pdf), "-"],
        check=True,
        capture_output=True,
        text=True,
    )
    lines = (line.replace("\f", "") for line in proc.stdout.split("\n"))
    return [line for line in lines if not FOOTER.match(line)]


def table(lines, number, stop):
    """The lines of Table `number`, from its caption to the first line `stop` matches."""
    caption = re.compile(rf"^\s*Table {re.escape(number)} – [^.]*$")
    starts = [i for i, line in enumerate(lines) if caption.match(line)]
    if len(starts) != 1:
        raise SystemExit(f"Table {number}: {len(starts)} captions")
    stop = re.compile(stop)
    rows = []
    for line in lines[starts[0] + 1 :]:
        if stop.match(line):
            return rows
        rows.append(line)
    raise SystemExit(f"Table {number}: no end")


def cells(line):
    """A line split where two or more spaces stand."""
    return re.findall(r"\S+(?: \S+)*", line)


def prove(table_number, holds, what):
    if not holds:
        raise SystemExit(f"Table {table_number}: {what}")


def level_limits(lines):
    """Table A-1. A level is named by ten times its number, and level 1b by 9."""
    levels = []
    for line in table(lines, "A-1", r"^Levels with non-integer"):
        row = cells(line)
        if len(row) != 9 or not re.fullmatch(r"\d(\.\d)?b?", row[0]):
            continue
        name = 9 if row[0] == "1b" else round(float(row[0]) * 10)
        limits = [0 if cell == "-" else int(cell.replace(" ", "")) for cell in row[1:]]
        levels.append([name, *limits])
    prove("A-1", len(levels) == 20, f"{len(levels)} levels")
    names = [level[0] for level in levels]
    prove("A-1", names[:2] == [10, 9], "levels 1 and 1b do not lead")
    prove("A-1", names[2:] == sorted(set(names[2:])), "the levels do not rise")
    for lower, higher in zip(levels, levels[1:]):
        rises = all(a <= b for a, b in zip(lower[1:6], higher[1:6]))
        prove("A-1", rises, f"a limit falls from level {lower[0]} to {higher[0]}")
        prove("A-1", lower[6] <= higher[6], "MaxVmvR falls")
    prove("A-1", all(0 < limit for level in levels for limit in level[1:8]), "a limit is missing")
    prove("A-1", all(level[2] <= level[3] for level in levels), "MaxDpbMbs is under MaxFS")
    rows = ", ".join("[" + ", ".join(map(str, level)) + "]" for level in levels)
    return [
        "/// Table A-1: for each level, from the lowest, ten times its level number (9",
        "/// for level 1b), then `MaxMBPS`, `MaxFS`, `MaxDpbMbs`, `MaxBR`, `MaxCPB`,",
        "/// `MaxVmvR`, `MinCR` and `MaxMvsPer2Mb`, which is 0 where there is no limit.",
        f"pub(super) const LEVEL_LIMITS: [[u32; 9]; {len(levels)}] = [{rows}];",
    ]


TABLES = [level_limits]


def generate(lines, pin):
    source = [
        "//! Tables of the specification.",
        "//!",
        "//! Generated mechanically from Recommendation ITU-T H.264, edition",
        f"//! {pin['version']} (`{pin['name']}`), by `tools/extract-h264/extract.py`.",
    ]
    for read in TABLES:
        source += ["", *read(lines)]
    proc = subprocess.run(
        ["rustfmt", "--edition", "2024"],
        input="\n".join(source) + "\n",
        check=True,
        capture_output=True,
        text=True,
    )
    return proc.stdout


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--spec", type=pathlib.Path, required=True, help="the pinned H.264 PDF")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    root = pathlib.Path(__file__).resolve().parent.parent.parent
    pin = tomllib.loads((root / "codec" / "h264-spec.toml").read_text())
    content = generate(body(args.spec), pin)
    out = root / OUTPUT
    if not args.check:
        out.write_text(content)
        print(f"wrote {OUTPUT}")
    elif not out.exists() or out.read_text() != content:
        print(f"out of date: {OUTPUT}", file=sys.stderr)
        return 1
    else:
        print(f"verified {OUTPUT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
