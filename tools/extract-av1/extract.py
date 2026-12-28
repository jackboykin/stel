#!/usr/bin/env python3
"""Extract AV1 specification tables from the pinned AV1 specification PDF into
plain Rust, for the tables manifest.json names.

The specification text comes from `pdftotext -layout`, page headers and footers
stripped. Symbol constants are read from Section 3 and the enumeration tables
of Sections 6 and 7, and used to evaluate both array dimensions and symbolic
elements. Every extracted array is verified against its declared dimensions and
its target integer type.
"""

import argparse
import ast
import json
import math
import pathlib
import re
import subprocess
import sys
import tomllib
from collections import defaultdict

import rules
import syntax

INT_BOUNDS = {
    "u8": (0, 255),
    "u16": (0, 65535),
    "u32": (0, (1 << 32) - 1),
    "usize": (0, (1 << 32) - 1),
    "i8": (-128, 127),
    "i16": (-32768, 32767),
    "i32": (-(1 << 31), (1 << 31) - 1),
}

TOKEN_RE = re.compile(r"\s*(?:([{}(),+\-*]|<<)|([A-Za-z_][A-Za-z0-9_]*)|(\d+))")


def pdf_text(spec_pdf):
    proc = subprocess.run(
        ["pdftotext", "-layout", str(spec_pdf), "-"],
        check=True,
        capture_output=True,
        text=True,
    )
    return proc.stdout


def clean_text(raw):
    lines = []
    for line in raw.split("\n"):
        if "AV1 Bitstream & Decoding Process Specification" in line and line.lstrip(
            "\f "
        ).startswith("AV1 Bitstream"):
            continue
        if re.match(r"^\s*Section:.*Page \d+ of \d+\s*$", line):
            continue
        lines.append(line)
    return "\n".join(lines)


def eval_expr(expr, constants):
    tree = ast.parse(" ".join(expr.split()), mode="eval")

    def walk(node):
        if isinstance(node, ast.Expression):
            return walk(node.body)
        if isinstance(node, ast.Constant) and isinstance(node.value, int):
            return node.value
        if isinstance(node, ast.Name):
            if node.id not in constants:
                raise SystemExit(f"unknown constant {node.id!r} in {expr!r}")
            return constants[node.id]
        if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
            return -walk(node.operand)
        if isinstance(node, ast.BinOp):
            left = walk(node.left)
            right = walk(node.right)
            if isinstance(node.op, ast.Add):
                return left + right
            if isinstance(node.op, ast.Sub):
                return left - right
            if isinstance(node.op, ast.Mult):
                return left * right
            if isinstance(node.op, ast.LShift):
                return left << right
        raise SystemExit(f"unsupported expression {expr!r}")

    return walk(tree)


def parse_constants(text):
    constants = {}

    sec3_start = text.index("\n3. Symbols and abbreviated terms\n")
    sec4_start = text.index("\n4. Conventions\n", sec3_start)
    sec3 = text[sec3_start:sec4_start]

    pending = []
    for line in sec3.splitlines():
        m = re.match(
            r"^\s+([A-Z][A-Z0-9_]+)\s{2,}(\(\s*1\s*<<\s*\d+\s*\)\s*-\s*1|\d+\s*(?:<<|\*)\s*\d+|1\s*<<|\d+)\s",
            line,
        )
        if not m:
            continue
        name, val = m.group(1), m.group(2).strip()
        if val == "1 <<":
            continue
        pending.append((name, val))
    for name, val in pending:
        constants[name] = eval_expr(val, constants)
    if "SUPERRES_FILTER_BITS" in constants:
        constants["SUPERRES_FILTER_SHIFTS"] = 1 << constants["SUPERRES_FILTER_BITS"]

    # Section 6 and 7 named enumeration tables: `value   NAME` or `NAME   value`.
    sec6_start = text.index("\n6.2. OBU semantics\n")
    sec8_start = text.index("\n8. Parsing process\n", sec6_start)
    body = text[sec6_start:sec8_start]
    enum_prefixes = (
        "BLOCK_",
        "TX_",
        "RESTORE_",
        "WEDGE_",
        "PARTITION_",
        "DC_PRED",
        "V_PRED",
        "H_PRED",
        "D45_PRED",
        "D135_PRED",
        "D113_PRED",
        "D157_PRED",
        "D203_PRED",
        "D67_PRED",
        "SMOOTH_",
        "PAETH_PRED",
        "UV_CFL_PRED",
        "INTRA_FRAME",
        "LAST_FRAME",
        "LAST2_FRAME",
        "LAST3_FRAME",
        "GOLDEN_FRAME",
        "BWDREF_FRAME",
        "ALTREF2_FRAME",
        "ALTREF_FRAME",
    )
    for line in body.splitlines():
        m = re.match(r"^\s*(-?\d+)\s{4,}([A-Z][A-Z0-9_]+)\s*$", line)
        if m:
            val, name = int(m.group(1)), m.group(2)
            if name.startswith(enum_prefixes):
                constants.setdefault(name, val)
            continue
        m = re.match(r"^\s*\d+\s{4,}(\d+)\s{4,}(RESTORE_[A-Z0-9_]+)\s*$", line)
        if m:
            constants[m.group(2)] = int(m.group(1))
            continue
        m = re.match(r"^\s*(WEDGE_[A-Z0-9_]+)\s{4,}(\d+)\s*$", line)
        if m:
            constants[m.group(1)] = int(m.group(2))
    return constants


def strip_comments(src):
    src = re.sub(r"/\*.*?\*/", " ", src, flags=re.S)
    src = re.sub(r"//[^\n]*", "", src)
    return src


def extract_brace_block(src, open_pos):
    depth = 0
    for i in range(open_pos, len(src)):
        ch = src[i]
        if ch == "{":
            depth += 1
        elif ch == "}":
            depth -= 1
            if depth == 0:
                return src[open_pos : i + 1]
    raise SystemExit("unterminated brace block in specification table")


def parse_initializer(block, constants):
    tokens = []
    pos = 0
    clean = strip_comments(block)
    while pos < len(clean):
        if clean[pos].isspace():
            pos += 1
            continue
        m = TOKEN_RE.match(clean, pos)
        if not m:
            snippet = clean[pos : pos + 40]
            raise SystemExit(f"unexpected token in table: {snippet!r}")
        tok = m.group(1) or m.group(2) or m.group(3)
        tokens.append(tok)
        pos = m.end()

    idx = 0

    def parse_value():
        nonlocal idx
        if tokens[idx] == "{":
            idx += 1
            items = []
            while tokens[idx] != "}":
                items.append(parse_value())
                if tokens[idx] == ",":
                    idx += 1
            idx += 1
            return items
        expr_parts = []
        while tokens[idx] not in (",", "}"):
            if (
                expr_parts
                and re.match(r"^[A-Za-z0-9_]+$", expr_parts[-1])
                and re.match(r"^[A-Za-z0-9_]+$", tokens[idx])
            ):
                break
            expr_parts.append(tokens[idx])
            idx += 1
        return eval_expr(" ".join(expr_parts), constants)

    result = parse_value()
    if idx != len(tokens):
        raise SystemExit("trailing tokens after table initializer")
    return result


def verify_shape(name, data, dims, ty):
    lo, hi = INT_BOUNDS[ty]

    def check(node, level):
        if level == len(dims):
            if not isinstance(node, int):
                raise SystemExit(f"{name}: expected scalar at depth {level}")
            if not (lo <= node <= hi):
                raise SystemExit(f"{name}: value {node} out of range for {ty}")
            return
        if not isinstance(node, list) or len(node) != dims[level]:
            got = len(node) if isinstance(node, list) else type(node).__name__
            raise SystemExit(f"{name}: dim {level} expected {dims[level]}, got {got}")
        for child in node:
            check(child, level + 1)

    check(data, 0)


def extract_table(text, name, ty, constants):
    pattern = re.compile(
        rf"(?m)^\s*{re.escape(name)}\s*((?:\[[^\]]+\]\s*)+)=\s*\{{",
        flags=re.S,
    )
    m = pattern.search(text)
    if not m:
        raise SystemExit(f"table {name} not found in specification")
    dim_strs = re.findall(r"\[([^\]]+)\]", m.group(1))
    dims = [eval_expr(d, constants) for d in dim_strs]
    open_pos = m.end() - 1
    block = extract_brace_block(text, open_pos)
    data = parse_initializer(block, constants)
    verify_shape(name, data, dims, ty)
    return data


def declare(vis, name, ty, data):
    """The Rust item for a table: a `static` where a copy at each use would be big."""
    dims, node = [], data
    while isinstance(node, list):
        dims.append(len(node))
        node = node[0]
    size = {"u8": 1, "i8": 1, "u16": 2, "i16": 2, "u32": 4, "i32": 4, "u64": 8, "usize": 8}[ty]
    kind = "static" if math.prod(dims) * size >= 4096 else "const"
    return f"{vis} {kind} {name}: {rust_type(dims, ty)} = {format_array(data)};"


def rust_type(dims, ty):
    t = ty
    for d in reversed(dims):
        t = f"[{t}; {d}]"
    return t


def format_array(node):
    if isinstance(node, int):
        return str(node)
    return "[" + ", ".join(format_array(x) for x in node) + "]"


def rustfmt(source):
    proc = subprocess.run(
        ["rustfmt", "--edition", "2024"],
        input=source,
        check=True,
        capture_output=True,
        text=True,
    )
    return proc.stdout


def header(pin, doc):
    return [
        f"//! {doc}",
        "//!",
        f"//! Generated mechanically from the AV1 Bitstream & Decoding Process Specification,",
        f"//! version {pin['version']} (`{pin['url']}`), by `tools/extract-av1/extract.py`.",
        "",
    ]


def generate_file(text, pin, constants, entry):
    def table(name, ty="i32"):
        return extract_table(text, name, ty, constants)

    vis = "pub" if entry.get("public") else "pub(super)"
    lines = header(pin, entry["doc"])
    for t in entry["tables"]:
        lines.append(declare(vis, t["name"].upper(), t["type"], table(t["name"], t["type"])))
    for rule in entry.get("rules", []):
        for name, (ty, data) in getattr(rules, rule)(table).items():
            lines += ["#[cfg(test)]"] if isinstance(data, int) else []
            lines.append(declare(vis, name, ty, data))
    return rustfmt("\n".join(lines) + "\n")


def named_constants(text, constants, names):
    """The value of each name, from the tables of section 3 or, as `value NAME`, of section 6."""
    body = text[text.index("\n6.2. OBU semantics\n") : text.index("\n7. Decoding process\n")]
    found = dict(constants)
    for name in names - set(found):
        values = set(re.findall(rf"(?m)^(?:\s+\d+)?\s+(\d+)\s{{2,}}{name}(?:\s{{2,}}.*)?$", body))
        if len(values) != 1:
            raise SystemExit(f"{name} has the values {sorted(values)}")
        found[name] = int(values.pop())
    return found


def generate_syntax(text, pin, constants, manifest, crate):
    compiler = syntax.Compiler(text, manifest, crate)
    compiler.compile(defaultdict(int))
    source = compiler.compile(
        named_constants(text, constants, compiler.constants | set(manifest["constants"]))
    )
    head = header(pin, "5.5 and 5.9: the sequence and frame headers.")
    uses = "use super::super::Error;\nuse super::frame::{PAST, Syntax};\n"
    uses += f"use super::tables_defs::{{{', '.join(sorted(compiler.tables))}}};\n\n"
    return rustfmt("\n".join(head) + uses + source)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--spec", type=pathlib.Path, required=True, help="the pinned AV1 spec PDF")
    ap.add_argument("--check", action="store_true")
    args = ap.parse_args()

    tool = pathlib.Path(__file__).resolve().parent
    root = tool.parent.parent
    pin = tomllib.loads((root / "codec" / "av1-spec.toml").read_text())
    manifest = json.loads((tool / "manifest.json").read_text())

    text = clean_text(pdf_text(args.spec))
    constants = parse_constants(text)

    program = json.loads((tool / "syntax.json").read_text())
    crate = (root / "codec/src/av1/frame.rs").read_text()
    files = {e["output"]: generate_file(text, pin, constants, e) for e in manifest["files"]}
    files[program["output"]] = generate_syntax(text, pin, constants, program, crate)
    stale = []
    for name, content in files.items():
        out = root / name
        if args.check:
            if not out.exists() or out.read_text() != content:
                stale.append(name)
        else:
            out.write_text(content)
            print(f"wrote {name}")

    if args.check:
        for s in stale:
            print(f"out of date: {s}", file=sys.stderr)
        if stale:
            return 1
        print(f"verified {len(files)} files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
